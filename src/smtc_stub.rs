//! Stub de SMTC para plataformas sin soporte.

use std::sync::{Arc, Mutex};

use crate::{Action, LoopMode};

pub struct Track {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

pub struct Snapshot {
    pub track: Option<Track>,
    pub playing: bool,
    pub position: f64,
    pub shuffle: bool,
    pub loop_mode: LoopMode,
}

pub struct Mpris;

impl Mpris {
    pub fn spawn(_actions: Arc<Mutex<Vec<Action>>>, _ctx: egui::Context) -> Option<Self> {
        None
    }

    pub fn state(&self, _snapshot: Snapshot) {}

    pub fn position(&self, _secs: f64) {}

    pub fn seeked(&self, _secs: f64) {}
}

pub fn bus_check() -> std::result::Result<String, String> {
    Err(String::from(crate::i18n::tr("SMTC no disponible en esta plataforma")))
}
