//! Integración MPRIS: APOLO se anuncia en el bus de sesión para que el
//! escritorio (panel, pantalla de bloqueo, auriculares Bluetooth, `playerctl`…)
//! pueda ver qué suena y controlarlo.
//!
//! El jugador de `mpris-server` es de un solo hilo (`Rc`), así que vive en su
//! propio hilo con un runtime de `zruntime`. La interfaz solo le manda
//! instantáneas por un canal; los controles que llegan por D-Bus vuelven a la
//! interfaz como [`Action`]s.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mpris_server::zbus::Result;
use mpris_server::{LoopStatus, Metadata, PlaybackStatus, Player, Time, TrackId};

use crate::{Action, LoopMode};

/// Datos de la pista que se publican en MPRIS.
pub struct Track {
    /// Identificador estable de la pista (se usa como `mpris:trackid`).
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

/// Estado completo que la interfaz envía al hilo de MPRIS cuando cambia algo.
pub struct Snapshot {
    pub track: Option<Track>,
    pub playing: bool,
    pub position: f64,
    pub volume: f32,
    pub shuffle: bool,
    pub loop_mode: LoopMode,
}

enum Cmd {
    State(Snapshot),
    Position(f64),
    Seeked(f64),
}

/// Mango de la interfaz hacia el hilo que habla con D-Bus.
pub struct Mpris {
    tx: Sender<Cmd>,
}

impl Mpris {
    /// Arranca el hilo de MPRIS. Devuelve `None` si no se pudo crear el hilo;
    /// si no hay bus de sesión, el hilo termina solo y la app sigue igual.
    pub fn spawn(actions: Arc<Mutex<Vec<Action>>>, ctx: egui::Context) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        // El runtime de zbus se despierta con este canal, así que el hilo de
        // MPRIS no necesita temporizadores propios.
        let (tick_tx, tick_rx) = async_channel::unbounded();
        std::thread::Builder::new()
            .name(String::from("apolo-mpris"))
            .spawn(move || {
                std::thread::spawn(move || {
                    while tick_tx.send_blocking(()).is_ok() {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                });
                run(rx, actions, ctx, tick_rx);
            })
            .ok()?;
        Some(Self { tx })
    }

    pub fn state(&self, snapshot: Snapshot) {
        let _ = self.tx.send(Cmd::State(snapshot));
    }

    pub fn position(&self, secs: f64) {
        let _ = self.tx.send(Cmd::Position(secs));
    }

    pub fn seeked(&self, secs: f64) {
        let _ = self.tx.send(Cmd::Seeked(secs));
    }
}

fn run(rx: Receiver<Cmd>, actions: Arc<Mutex<Vec<Action>>>, ctx: egui::Context, tick: async_channel::Receiver<()>) {
    let runtime: zruntime::Runtime<zruntime::Local> = match zruntime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("MPRIS no disponible: {err}");
            return;
        }
    };
    let connected = runtime.block_on(async {
        let player = build_player().await?;

        let push = {
            let actions = actions.clone();
            let ctx = ctx.clone();
            move |action: Action| {
                if let Ok(mut pending) = actions.lock() {
                    pending.push(action);
                }
                ctx.request_repaint();
            }
        };

        player.connect_play_pause({
            let push = push.clone();
            move |_| push(Action::PlayPause)
        });
        player.connect_play({
            let push = push.clone();
            move |player| {
                if player.playback_status() != PlaybackStatus::Playing {
                    push(Action::PlayPause);
                }
            }
        });
        player.connect_pause({
            let push = push.clone();
            move |player| {
                if player.playback_status() == PlaybackStatus::Playing {
                    push(Action::PlayPause);
                }
            }
        });
        player.connect_stop({
            let push = push.clone();
            move |_| push(Action::Stop)
        });
        player.connect_next({
            let push = push.clone();
            move |_| push(Action::Next)
        });
        player.connect_previous({
            let push = push.clone();
            move |_| push(Action::Prev)
        });
        player.connect_seek({
            let push = push.clone();
            move |player, offset| {
                let base = player.position().as_micros() as f64 / 1_000_000.0;
                let delta = offset.as_micros() as f64 / 1_000_000.0;
                push(Action::Seek((base + delta).max(0.0)));
            }
        });
        player.connect_set_position({
            let push = push.clone();
            move |_, _, position| push(Action::Seek(secs_from(position)))
        });
        player.connect_set_volume({
            let push = push.clone();
            move |_, volume| push(Action::SetVolume(volume as f32))
        });
        player.connect_set_shuffle({
            let push = push.clone();
            move |_, shuffle| push(Action::SetShuffle(shuffle))
        });
        player.connect_set_loop_status({
            let push = push.clone();
            move |_, status| {
                push(Action::SetLoop(match status {
                    LoopStatus::None => LoopMode::Off,
                    LoopStatus::Track => LoopMode::One,
                    LoopStatus::Playlist => LoopMode::All,
                }))
            }
        });
        player.connect_quit({
            let push = push.clone();
            move |_| push(Action::Quit)
        });

        // El servidor atiende las llamadas D-Bus; el bucle de comandos aplica
        // lo que pide la interfaz. Ambos viven en este mismo runtime.
        zruntime::spawn_local(player.run()).detach();
        command_loop(&player, rx, tick).await;
        Ok::<(), mpris_server::zbus::Error>(())
    });

    if let Err(err) = connected {
        eprintln!("MPRIS no disponible: {err}");
    }
}

async fn command_loop(player: &Player, rx: Receiver<Cmd>, tick: async_channel::Receiver<()>) {
    let mut last_key = String::new();
    while tick.recv().await.is_ok() {
        loop {
            match rx.try_recv() {
                Ok(Cmd::State(snapshot)) => apply_state(player, &mut last_key, snapshot).await,
                Ok(Cmd::Position(secs)) => player.set_position(time(secs)),
                Ok(Cmd::Seeked(secs)) => {
                    let _ = player.seeked(time(secs)).await;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
    }
}

async fn apply_state(player: &Player, last_key: &mut String, snapshot: Snapshot) {
    let has_track = snapshot.track.is_some();
    match snapshot.track {
        Some(track) => {
            if track.key != *last_key {
                *last_key = track.key.clone();
                let _ = player.set_metadata(metadata_for(&track)).await;
            }
        }
        None => {
            if !last_key.is_empty() {
                last_key.clear();
                let _ = player.set_metadata(Metadata::new()).await;
            }
        }
    }

    let status = if !has_track {
        PlaybackStatus::Stopped
    } else if snapshot.playing {
        PlaybackStatus::Playing
    } else {
        PlaybackStatus::Paused
    };
    let _ = player.set_playback_status(status).await;
    let _ = player.set_shuffle(snapshot.shuffle).await;
    let _ = player
        .set_loop_status(match snapshot.loop_mode {
            LoopMode::Off => LoopStatus::None,
            LoopMode::All => LoopStatus::Playlist,
            LoopMode::One => LoopStatus::Track,
        })
        .await;
    let _ = player.set_volume(snapshot.volume as f64).await;
    player.set_position(time(snapshot.position));
}

async fn build_player() -> Result<Player> {
    Player::builder("apolo")
        .identity("APOLO")
        .desktop_entry("apolo")
        .can_quit(true)
        .can_raise(false)
        .can_play(true)
        .can_pause(true)
        .can_seek(true)
        .can_control(true)
        .can_go_next(true)
        .can_go_previous(true)
        .build()
        .await
}

fn metadata_for(track: &Track) -> Metadata {
    let mut builder = Metadata::builder().title(track.title.clone());
    if !track.artist.trim().is_empty() {
        builder = builder.artist([track.artist.clone()]);
    }
    if !track.album.trim().is_empty() {
        builder = builder.album(track.album.clone());
    }
    if track.duration > 0.0 {
        builder = builder.length(time(track.duration));
    }
    let path = format!("/org/apolo/track/{}", track.key);
    if let Ok(id) = TrackId::try_from(path) {
        builder = builder.trackid(id);
    }
    builder.build()
}

fn time(secs: f64) -> Time {
    Time::from_micros((secs.max(0.0) * 1_000_000.0).round() as i64)
}

fn secs_from(time: Time) -> f64 {
    time.as_micros() as f64 / 1_000_000.0
}

/// Comprueba que se puede registrar un reproductor MPRIS en el bus de sesión
/// (se usa desde `--check`). Devuelve el nombre publicado.
pub fn bus_check() -> std::result::Result<String, String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let suffix = format!("apolo-check-{}", std::process::id());
        let name = format!("org.mpris.MediaPlayer2.{suffix}");
        let result = zruntime::block_on(async {
            match Player::builder(&suffix)
                .identity("APOLO")
                .can_play(true)
                .build()
                .await
            {
                Ok(_player) => Ok(name),
                Err(err) => Err(err.to_string()),
            }
        });
        let _ = tx.send(result);
    });
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| String::from(crate::i18n::tr("el bus de sesión no respondió")))?
}
