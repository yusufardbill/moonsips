//! Login satu admin, sesi, dan middleware `require_admin` (TRD §8).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use askama::Template;
use axum::extract::{Form, Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;
use tower_sessions::Session;

use super::error::AppResult;
use super::{AppState, render};

/// Key di data sesi yang menandakan admin sudah login.
const SESSION_ADMIN: &str = "admin";

const MAX_FAILURES: usize = 5;
const WINDOW: Duration = Duration::from_secs(10 * 60);
const LOCKOUT: Duration = Duration::from_secs(10 * 60);

/// Penghitung gagal login di memori: 5× gagal dalam 10 menit → kunci 10 menit.
///
/// `Mutex` dibutuhkan karena banyak request bisa jalan bersamaan di thread
/// berbeda. Rust memaksa kita membungkus data bersama dengan Mutex —
/// kalau lupa, kode tidak akan compile (beda dengan Go yang baru ketahuan
/// saat `go run -race`).
#[derive(Default)]
pub struct LoginLimiter {
    inner: Mutex<LimiterState>,
}

#[derive(Default)]
struct LimiterState {
    failures: Vec<Instant>,
    locked_until: Option<Instant>,
}

impl LoginLimiter {
    /// `Some(sisa)` kalau sedang dikunci.
    pub fn locked_for(&self) -> Option<Duration> {
        let state = self.inner.lock().expect("mutex tidak boleh poisoned");
        state
            .locked_until
            .and_then(|until| until.checked_duration_since(Instant::now()))
    }

    pub fn record_failure(&self) {
        let mut state = self.inner.lock().expect("mutex tidak boleh poisoned");
        let now = Instant::now();
        // Buang catatan yang lebih tua dari 10 menit.
        state.failures.retain(|t| now.duration_since(*t) < WINDOW);
        state.failures.push(now);
        if state.failures.len() >= MAX_FAILURES {
            state.locked_until = Some(now + LOCKOUT);
            state.failures.clear();
        }
    }

    pub fn reset(&self) {
        let mut state = self.inner.lock().expect("mutex tidak boleh poisoned");
        *state = LimiterState::default();
    }
}

/// Middleware: kalau belum login, arahkan ke /login.
///
/// Middleware di axum hanyalah fungsi async yang menerima request dan
/// `Next` (sisa rantai handler). Mirip `func(next http.Handler) http.Handler` di Go.
pub async fn require_admin(session: Session, req: Request, next: Next) -> Response {
    let is_admin = session
        .get::<bool>(SESSION_ADMIN)
        .await
        .ok()
        .flatten()
        .unwrap_or(false);
    if is_admin {
        next.run(req).await
    } else {
        Redirect::to("/login").into_response()
    }
}

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage {
    error: Option<String>,
}

pub async fn login_page(session: Session) -> AppResult<Response> {
    if session.get::<bool>(SESSION_ADMIN).await.ok().flatten() == Some(true) {
        return Ok(Redirect::to("/").into_response());
    }
    Ok(render(LoginPage { error: None })?.into_response())
}

/// `#[derive(Deserialize)]` membuat serde bisa mengisi struct dari form POST.
#[derive(Deserialize)]
pub struct LoginForm {
    password: String,
}

pub async fn login_submit(
    State(state): State<AppState>,
    session: Session,
    Form(form): Form<LoginForm>,
) -> AppResult<Response> {
    if let Some(left) = state.limiter.locked_for() {
        let minutes = left.as_secs() / 60 + 1;
        let page = LoginPage {
            error: Some(format!(
                "Terlalu banyak percobaan. Coba lagi dalam {minutes} menit."
            )),
        };
        return Ok(render(page)?.into_response());
    }

    // Argon2 sengaja lambat (puluhan ms) supaya sulit di-brute-force.
    // `spawn_blocking` memindahkan kerja berat CPU ke thread terpisah supaya
    // runtime async tidak tersendat melayani request lain.
    let hash = state.config.admin_password_hash.clone();
    let ok = tokio::task::spawn_blocking(move || verify_password(&form.password, &hash))
        .await
        .map_err(anyhow::Error::from)?;

    if !ok {
        state.limiter.record_failure();
        let page = LoginPage {
            error: Some("Kata sandi salah.".into()),
        };
        return Ok(render(page)?.into_response());
    }

    state.limiter.reset();
    // Ganti ID sesi setelah login (mencegah session fixation).
    session.cycle_id().await.map_err(anyhow::Error::from)?;
    session
        .insert(SESSION_ADMIN, true)
        .await
        .map_err(anyhow::Error::from)?;
    Ok(Redirect::to("/").into_response())
}

pub async fn logout(session: Session) -> AppResult<Redirect> {
    session.flush().await.map_err(anyhow::Error::from)?;
    Ok(Redirect::to("/login"))
}

/// Cocokkan password dengan hash argon2 (format PHC `$argon2id$...`).
pub fn verify_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => {
            tracing::error!("ADMIN_PASSWORD_HASH bukan hash argon2 yang valid");
            false
        }
    }
}

/// Dipakai subcommand `moonsips hash-password`.
pub fn hash_password(password: &str) -> anyhow::Result<String> {
    // Salt acak 16 byte dari `rand` (CSPRNG yang di-seed OS), lalu di-encode base64.
    let salt_bytes: [u8; 16] = rand::random();
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|e| anyhow::anyhow!("gagal membuat salt: {e}"))?;
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("gagal hash password: {e}"))?;
    Ok(hash.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_verify_roundtrip() {
        let hash = hash_password("rahasia").unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("rahasia", &hash));
        assert!(!verify_password("salah", &hash));
        assert!(!verify_password("rahasia", "bukan-hash"));
    }

    #[test]
    fn limiter_locks_after_five_failures() {
        let limiter = LoginLimiter::default();
        for _ in 0..4 {
            limiter.record_failure();
        }
        assert!(limiter.locked_for().is_none());
        limiter.record_failure();
        assert!(limiter.locked_for().is_some());
        limiter.reset();
        assert!(limiter.locked_for().is_none());
    }
}
