//! Logika bisnis murni — tanpa I/O.
//!
//! Di Rust, satu file = satu modul. `mod.rs` ini mendaftarkan sub-modul
//! di folder `domain/`, dan `pub` membuatnya bisa dipakai dari luar.

pub mod billing;
pub mod date;
pub mod money;
pub mod order;
pub mod paycode;
pub mod phone;
pub mod variant;
pub mod vcard;
