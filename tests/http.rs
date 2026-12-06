//! Test HTTP end-to-end tanpa membuka port: router dipanggil langsung lewat
//! `tower::ServiceExt::oneshot` (TRD §9).
//!
//! File di folder `tests/` adalah crate terpisah yang memakai `moonsips`
//! sebagai library — persis seperti pengguna luar.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use moonsips::config::Config;
use moonsips::web::{self, AppState, auth};
use tower::ServiceExt; // menyediakan method `.oneshot()`

const PASSWORD: &str = "rahasia123";

async fn app() -> (Router, sqlx::SqlitePool) {
    let pool = moonsips::db::test_pool().await;
    let config = Config {
        database_url: "sqlite::memory:".into(),
        bind_addr: "127.0.0.1:0".into(),
        base_url: "https://moonsips.test".into(),
        admin_password_hash: auth::hash_password(PASSWORD).unwrap(),
        static_dir: "static".into(),
        upload_dir: std::env::temp_dir().join("moonsips-test-uploads"),
    };
    let state = AppState {
        pool: pool.clone(),
        config: Arc::new(config),
        limiter: Arc::new(auth::LoginLimiter::default()),
    };
    (web::router(state).await.unwrap(), pool)
}

fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

fn post_form(uri: &str, body: &str, cookie: Option<&str>) -> Request<Body> {
    let mut req =
        Request::post(uri).header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    req.body(Body::from(body.to_string())).unwrap()
}

async fn body_text(res: axum::response::Response) -> String {
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// Login dan kembalikan header Cookie untuk request berikutnya.
async fn login(app: &Router) -> String {
    let res = app
        .clone()
        .oneshot(post_form("/login", &format!("password={PASSWORD}"), None))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    let set_cookie = res.headers()[header::SET_COOKIE].to_str().unwrap();
    // Cookie produksi wajib aman (BASE_URL https).
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("Secure"));
    assert!(set_cookie.contains("SameSite=Lax"));
    set_cookie.split(';').next().unwrap().to_string()
}

#[tokio::test]
async fn admin_pages_redirect_to_login() {
    let (app, _) = app().await;
    for uri in ["/", "/products", "/batches", "/settings", "/orders/1/wa"] {
        let res = app.clone().oneshot(get(uri)).await.unwrap();
        assert_eq!(res.status(), StatusCode::SEE_OTHER, "{uri}");
        assert_eq!(res.headers()[header::LOCATION], "/login", "{uri}");
    }
}

#[tokio::test]
async fn healthz_and_unknown_pay_code() {
    let (app, _) = app().await;
    let res = app.clone().oneshot(get("/healthz")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app.clone().oneshot(get("/bayar/AAAAAAAAAA")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let res = app.clone().oneshot(get("/bayar/pendek")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn pwa_files_are_public_and_linked() {
    let (app, _) = app().await;

    let res = app
        .clone()
        .oneshot(get("/manifest.webmanifest"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()[header::CONTENT_TYPE],
        "application/manifest+json"
    );
    let manifest = body_text(res).await;
    assert!(manifest.contains(r#""start_url": "/""#));
    // Setiap ikon di manifest harus benar-benar ada.
    let srcs: Vec<&str> = manifest
        .split(r#""src": ""#)
        .skip(1)
        .map(|s| s.split('"').next().unwrap())
        .collect();
    assert!(srcs.len() >= 3);
    for src in srcs {
        let res = app.clone().oneshot(get(src)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK, "{src}");
    }

    let res = app.clone().oneshot(get("/sw.js")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(
        res.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("javascript")
    );

    let res = app
        .clone()
        .oneshot(get("/static/offline.html"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let html = body_text(app.clone().oneshot(get("/login")).await.unwrap()).await;
    assert!(html.contains(r#"rel="manifest""#));
    assert!(html.contains("serviceWorker"));
}

#[tokio::test]
async fn invalid_menu_sheet_reopens_with_error() {
    let (app, _) = app().await;
    let cookie = login(&app).await;
    let res = app
        .clone()
        .oneshot(post_form(
            "/products",
            "name=Milktea&size_id=&size_name=Reguler&size_price=1&size_id=&size_name=reguler&size_price=2",
            Some(&cookie),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let html = body_text(res).await;
    assert!(html.contains("ditulis dua kali"));
    assert!(html.contains("data-autoopen"));
}

#[tokio::test]
async fn wrong_password_is_rejected() {
    let (app, _) = app().await;
    let res = app
        .clone()
        .oneshot(post_form("/login", "password=salah", None))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(body_text(res).await.contains("Kata sandi salah"));
}

#[tokio::test]
async fn full_flow_order_to_wa_and_pay_page() {
    let (app, pool) = app().await;
    let cookie = login(&app).await;
    let c = Some(cookie.as_str());

    // F1 + F2
    let res = app
        .clone()
        .oneshot(post_form(
            "/products",
            "name=Milktea&size_id=&size_name=Reguler&size_price=15000&size_id=&size_name=Large&size_price=20.000",
            c,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    let res = app
        .clone()
        .oneshot(post_form(
            "/batches",
            "name=PO+Jumat&delivery_date=2026-12-11",
            c,
        ))
        .await
        .unwrap();
    assert_eq!(res.headers()[header::LOCATION], "/batches/1");

    // F3: nomor 08xx dinormalisasi
    let res = app
        .clone()
        .oneshot(post_form(
            "/batches/1/orders/new",
            "name=Bu+Sari&phone=0812-3456-7890&qty_1=2&qty_2=1&shipping=5.000&note=",
            c,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    // F5: redirect ke wa.me dengan total yang benar
    let mut req = get("/orders/1/wa");
    req.headers_mut()
        .insert(header::COOKIE, cookie.parse().unwrap());
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FOUND);
    let loc = res.headers()[header::LOCATION].to_str().unwrap();
    assert!(loc.starts_with("https://wa.me/6281234567890?text="));
    // 2×15.000 (Reguler) + 1×20.000 (Large) + 5.000 ongkir
    assert!(loc.contains("Rp55.000"));
    assert!(loc.contains("https%3A%2F%2Fmoonsips.test%2Fbayar%2F"));

    // Halaman bayar publik: tanpa cookie, tanpa nomor WA
    let code: String = sqlx::query_scalar("SELECT pay_code FROM orders WHERE id = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let res = app
        .clone()
        .oneshot(get(&format!("/bayar/{code}")))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
    let html = body_text(res).await;
    assert!(html.contains("Halo Bu Sari"));
    assert!(html.contains("Rp55.000"));
    assert!(html.contains("Milktea Large ×1"));
    assert!(html.contains("Dibuat oleh ShaziaDev"));
    assert!(!html.contains("0812"));
    assert!(!html.contains("62812"));

    // F6 via htmx: respons berisi kartu + out-of-band summary/toast
    let mut req = post_form("/orders/1/paid", "", c);
    req.headers_mut()
        .insert("HX-Request", "true".parse().unwrap());
    let res = app.clone().oneshot(req).await.unwrap();
    let html = body_text(res).await;
    assert!(html.contains("pill-paid"));
    assert!(html.contains("hx-swap-oob"));

    // Aturan #5: order lunas tidak bisa dihapus
    let res = app
        .clone()
        .oneshot(post_form("/orders/1/delete", "", c))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

fn post_vcf(cookie: &str, vcf: &str) -> Request<Body> {
    let boundary = "XmoonsipsX";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"vcf\"; filename=\"kontak.vcf\"\r\n\
Content-Type: text/vcard\r\n\r\n{vcf}\r\n--{boundary}--\r\n"
    );
    Request::post("/customers/import")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::COOKIE, cookie)
        .body(Body::from(body))
        .unwrap()
}

/// ADR-023: impor kontak .vcf → pelanggan baru, nomor lama tidak diubah namanya.
#[tokio::test]
async fn import_contacts_from_vcf() {
    let (app, pool) = app().await;
    let cookie = login(&app).await;

    sqlx::query("INSERT INTO customers (name, phone) VALUES ('Ayu Lama', '6281234567890')")
        .execute(&pool)
        .await
        .unwrap();

    let vcf = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ayu Putri\r\nTEL;type=CELL:+62 812-3456-7890\r\nEND:VCARD\r\n\
BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Budi\r\nTEL;type=CELL:0813 1111 2222\r\nEND:VCARD\r\n\
BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Tanpa Nomor\r\nEND:VCARD\r\n";
    let res = app.clone().oneshot(post_vcf(&cookie, vcf)).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    let loc = res.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(loc, "/settings?added=1&existing=1&skipped=1#impor-kontak");

    let names: Vec<(String,)> = sqlx::query_as("SELECT name FROM customers ORDER BY phone")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(names, vec![("Ayu Lama".into(),), ("Budi".into(),)]);

    let page = body_text(
        app.clone()
            .oneshot(
                Request::get("/settings?added=1&existing=1&skipped=1")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(page.contains("1 pelanggan baru ditambahkan"));

    // Bukan file vCard → error ramah, bukan 500.
    let res = app
        .clone()
        .oneshot(post_vcf(&cookie, "halo"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body_text(res).await.contains("bukan file kontak"));
}
