//! Stub de MPRIS para Windows y Android.
//!
//! MPRIS usa D-Bus, que solo existe en Linux/Unix de escritorio. Este módulo
//! mantiene la misma interfaz que `mpris.rs` para que `main.rs` no necesite
//! ramas en cada llamada: donde no hay bus (Windows, Android) la integración
//! con el reproductor del sistema simplemente no está disponible y el resto de
//! la app funciona igual.

#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use crate::{Action, LoopMode};

/// Datos de la pista que se publicarían en MPRIS.
pub struct Track {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

/// Estado completo que se enviaría al hilo de MPRIS.
pub struct Snapshot {
    pub track: Option<Track>,
    pub playing: bool,
    pub position: f64,
    pub volume: f32,
    pub shuffle: bool,
    pub loop_mode: LoopMode,
}

/// Mango sin hilo: en Windows y Android nunca hay reproductor MPRIS.
pub struct Mpris;

impl Mpris {
    /// Siempre `None`: no hay bus de sesión que anunciar.
    pub fn spawn(_actions: Arc<Mutex<Vec<Action>>>, _ctx: egui::Context) -> Option<Self> {
        None
    }

    pub fn state(&self, _snapshot: Snapshot) {}

    pub fn position(&self, _secs: f64) {}

    pub fn seeked(&self, _secs: f64) {}
}

/// `--check`: MPRIS no existe fuera de Linux de escritorio, así que se omite.
pub fn bus_check() -> std::result::Result<String, String> {
    Err(String::from("MPRIS solo existe en Linux de escritorio"))
}
