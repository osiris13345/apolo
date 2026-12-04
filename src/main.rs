//! Lanzador de escritorio.
//!
//! Toda la aplicación vive en `lib.rs`: así Android puede cargarla como
//! biblioteca nativa y entrar por `android_main`, y el escritorio sigue
//! entrando por `fn main()`.

fn main() -> eframe::Result<()> {
    music_player::run_desktop()
}
