//! Bandeja del sistema vacía para plataformas sin bandeja (solo Linux y
//! Windows la tienen).

use super::Action;

/// Marcador sin función: `start` siempre devuelve `None`.
pub struct Tray;

impl Tray {
    pub fn start() -> Option<Self> {
        None
    }

    pub fn set_playing(&self, _playing: bool) {}

    pub fn poll(&self, _actions: &mut Vec<Action>, _show_window: &mut bool) {}
}
