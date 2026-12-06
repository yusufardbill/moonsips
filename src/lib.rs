//! MoonSips Pre-Order — library crate.
//!
//! Kode dibagi tiga lapis (TRD §4):
//! - `domain` : logika murni, tanpa I/O → gampang dites
//! - `db`     : query SQLite
//! - `web`    : handler HTTP yang merangkai keduanya
//!
//! `main.rs` hanya membaca config lalu menyalakan server. Logika ditaruh di
//! library (`lib.rs`) supaya bisa dipakai juga oleh integration test di `tests/`.

pub mod config;
pub mod db;
pub mod domain;
pub mod web;
