// MoonSips — JavaScript kecil untuk kenyamanan di HP.
// Semua fitur tetap jalan tanpa file ini (form POST biasa); JS hanya
// menambah: tombol +/-, total langsung, isi otomatis nomor WA, dan toast.
(function () {
  "use strict";

  // Format angka jadi "Rp47.000" — sama dengan `impl Display for Rupiah`.
  function formatRp(n) {
    return "Rp" + String(Math.max(0, Math.round(n))).replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  }
  function toInt(v) {
    var n = parseInt(String(v || "").replace(/[^\d]/g, ""), 10);
    return isNaN(n) ? 0 : n;
  }

  // ---------- Form order: stepper + total langsung ----------
  var form = document.getElementById("order-form");
  if (form) {
    var totalEl = document.getElementById("live-total");
    var recalc = function () {
      var sum = 0;
      form.querySelectorAll("input[data-price]").forEach(function (inp) {
        sum += toInt(inp.value) * toInt(inp.dataset.price);
      });
      var ship = document.getElementById("shipping");
      sum += ship ? toInt(ship.value) : 0;
      if (totalEl) totalEl.textContent = formatRp(sum);
    };

    form.addEventListener("click", function (e) {
      var btn = e.target.closest("[data-step]");
      if (!btn) return;
      var input = btn.parentElement.querySelector("input");
      var next = Math.min(9999, Math.max(0, toInt(input.value) + parseInt(btn.dataset.step, 10)));
      input.value = next;
      recalc();
    });
    form.addEventListener("input", recalc);

    // F8 ringan: pilih nama dari daftar saran → nomor WA terisi sendiri.
    var nameInput = document.getElementById("customer-name");
    var phoneInput = document.getElementById("customer-wa");
    if (nameInput && phoneInput) {
      nameInput.addEventListener("change", function () {
        var opts = document.querySelectorAll("#customer-suggestions option");
        for (var i = 0; i < opts.length; i++) {
          if (opts[i].value === nameInput.value && opts[i].dataset.phone) {
            phoneInput.value = opts[i].dataset.phone;
            break;
          }
        }
      });
    }
  }

  // ---------- Salin teks tagihan (cadangan kalau wa.me gagal) ----------
  document.addEventListener("click", function (e) {
    var btn = e.target.closest("[data-copy]");
    if (!btn) return;
    var el = document.querySelector(btn.dataset.copy);
    if (!el) return;
    var done = function () { btn.textContent = "Tersalin ✓"; };
    if (navigator.clipboard && window.isSecureContext) {
      navigator.clipboard.writeText(el.textContent).then(done);
    } else {
      var range = document.createRange();
      range.selectNodeContents(el);
      var sel = window.getSelection();
      sel.removeAllRanges();
      sel.addRange(range);
      try { document.execCommand("copy"); done(); } catch (_) { /* biarkan terseleksi */ }
    }
  });

  // ---------- Dialog tambah menu ----------
  document.addEventListener("click", function (e) {
    var open = e.target.closest("[data-open-dialog]");
    if (open) {
      var dlg = document.querySelector(open.dataset.openDialog);
      if (dlg && dlg.showModal) { dlg.showModal(); dlg.querySelector("input").focus(); }
    }
    var close = e.target.closest("[data-close-dialog]");
    if (close) close.closest("dialog").close();

    // Sheet menu: tambah / hapus baris ukuran.
    var add = e.target.closest("[data-add-size]");
    if (add) {
      var form = add.closest("form");
      var tpl = form.querySelector("template[data-size-template]");
      var rows = form.querySelector("[data-size-rows]");
      rows.appendChild(tpl.content.cloneNode(true));
      rows.lastElementChild.querySelector("input[name=size_name]").focus();
    }
    var remove = e.target.closest("[data-remove-size]");
    if (remove) {
      var row = remove.closest(".size-row");
      var list = row.parentElement;
      if (list.children.length > 1) {
        row.remove();
      } else {
        // Baris terakhir dikosongkan saja; server tetap minta minimal 1 ukuran.
        row.querySelectorAll("input:not([type=hidden])").forEach(function (i) { i.value = ""; });
      }
    }
  });

  // Sheet yang gagal disimpan (validasi) langsung dibuka lagi.
  var auto = document.querySelector("dialog[data-autoopen]");
  if (auto && auto.showModal) auto.showModal();

  // ---------- Pengaturan: sisip variabel + pratinjau ----------
  var tpl = document.getElementById("wa-template");
  var preview = document.getElementById("wa-preview");
  if (tpl && preview) {
    var render = function () {
      preview.textContent = tpl.value
        .replace(/\{nama\}/g, "Bu Sari")
        .replace(/\{total\}/g, "Rp47.000")
        .replace(/\{batch\}/g, "PO Jumat 12 Des")
        .replace(/\{link\}/g, location.origin + "/bayar/Ab12Cd34Ef");
    };
    tpl.addEventListener("input", render);
    document.querySelectorAll("[data-insert]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        // Sisipkan di posisi kursor, bukan selalu di akhir.
        var tag = btn.dataset.insert;
        var s = tpl.selectionStart, en = tpl.selectionEnd;
        tpl.value = tpl.value.slice(0, s) + tag + tpl.value.slice(en);
        tpl.focus();
        tpl.selectionStart = tpl.selectionEnd = s + tag.length;
        render();
      });
    });
    render();
  }

  // Pratinjau gambar QRIS sebelum disimpan.
  var qrisInput = document.getElementById("qris-input");
  if (qrisInput) {
    qrisInput.addEventListener("change", function () {
      var f = qrisInput.files && qrisInput.files[0];
      var img = document.getElementById("qris-preview");
      if (!f || !img) return;
      img.src = URL.createObjectURL(f);
      img.style.display = "";
      var empty = document.getElementById("qris-empty");
      if (empty) empty.style.display = "none";
    });
  }

  // ---------- Toast: hilang sendiri setelah 5 detik ----------
  var toastTimer;
  document.body.addEventListener("htmx:oobAfterSwap", function (e) {
    if (!e.detail.target || e.detail.target.id !== "toast") return;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () {
      var slot = document.getElementById("toast");
      if (slot) slot.innerHTML = "";
    }, 5000);
  });
})();
