//! Stub de YouTube para Android.
//!
//! YouTube Music se apoya en `yt-dlp`, un binario externo. Android no permite
//! ejecutar binarios sueltos desde el APK (y llevarlo con Python ocuparía
//! decenas de MB), así que en móvil el módulo real no se compila: aquí quedan
//! las mismas funciones, que solo responden que no está disponible.

#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Output;

/// YouTube Music no existe en esta plataforma.
pub const AVAILABLE: bool = false;

/// De dónde sale el yt-dlp que se está usando.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Managed,
    System,
    Missing,
}

/// Resultado de una actualización.
#[derive(Clone, Debug)]
pub struct Update {
    pub old: Option<String>,
    pub new: String,
}

fn unavailable() -> String {
    String::from("YouTube Music no está disponible en Android")
}

pub fn managed_path() -> PathBuf {
    PathBuf::new()
}

pub fn source() -> Source {
    Source::Missing
}

pub fn installed() -> bool {
    false
}

pub fn version() -> Option<String> {
    None
}

pub fn auto_update_due() -> bool {
    false
}

pub fn update() -> Result<Update, String> {
    Err(unavailable())
}

pub fn looks_outdated(_stderr: &str) -> bool {
    false
}

pub fn run(_args: &[String]) -> Result<Output, String> {
    Err(unavailable())
}

pub fn run_quiet(_args: &[String]) {}
