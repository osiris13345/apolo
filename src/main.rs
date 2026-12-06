//! Lanzador de APOLO.
//!
//! Toda la aplicación vive en `lib.rs`; aquí solo se entra por `fn main()`.

fn main() -> eframe::Result<()> {
    music_player::run_desktop()
}
