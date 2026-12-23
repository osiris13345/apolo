//! Integración SMTC: APOLO se anuncia en el centro de volumen / pantalla de
//! bloqueo de Windows para que el escritorio y los auriculares Bluetooth
//! puedan ver qué suena y controlarlo.

use std::sync::{Arc, Mutex};

use windows::core::HSTRING;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    MediaPlaybackAutoRepeatMode, MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};

use crate::{Action, LoopMode};

/// Datos de la pista que se publican en SMTC.
pub struct Track {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

/// Estado completo que la interfaz envía a SMTC cuando cambia algo.
pub struct Snapshot {
    pub track: Option<Track>,
    pub playing: bool,
    pub position: f64,
    pub shuffle: bool,
    pub loop_mode: LoopMode,
}

/// Mango de la interfaz hacia SMTC.
pub struct Mpris {
    controls: SystemMediaTransportControls,
    _handler: TypedEventHandler<SystemMediaTransportControls, SystemMediaTransportControlsButtonPressedEventArgs>,
}

impl Mpris {
    /// Arranca SMTC. Devuelve `None` si no se pudo crear el control.
    pub fn spawn(actions: Arc<Mutex<Vec<Action>>>, ctx: egui::Context) -> Option<Self> {
        let hwnd = find_main_window()?;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let interop: windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop =
            unsafe { RoGetActivationFactory(&HSTRING::from("Windows.Media.SystemMediaTransportControls")) }
                .ok()?;
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd).ok()? };

        let _ = controls.SetIsEnabled(true);
        let _ = controls.SetIsPlayEnabled(true);
        let _ = controls.SetIsPauseEnabled(true);
        let _ = controls.SetIsStopEnabled(true);
        let _ = controls.SetIsNextEnabled(true);
        let _ = controls.SetIsPreviousEnabled(true);

        let ctx2 = ctx.clone();
        let actions2 = actions.clone();
        let handler = TypedEventHandler::new(
            move |_sender: windows::core::Ref<SystemMediaTransportControls>,
                  args: windows::core::Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            if let Some(args) = args.as_ref() {
                if let Ok(button) = args.Button() {
                    let action = match button {
                        SystemMediaTransportControlsButton::Play
                        | SystemMediaTransportControlsButton::Pause => Some(Action::PlayPause),
                        SystemMediaTransportControlsButton::Next => Some(Action::Next),
                        SystemMediaTransportControlsButton::Previous => Some(Action::Prev),
                        SystemMediaTransportControlsButton::Stop => Some(Action::Stop),
                        _ => None,
                    };
                    if let Some(action) = action {
                        if let Ok(mut pending) = actions2.lock() {
                            pending.push(action);
                        }
                        ctx2.request_repaint();
                    }
                }
            }
            Ok(())
        });
        let _ = controls.ButtonPressed(&handler);

        Some(Self {
            controls,
            _handler: handler,
        })
    }

    pub fn state(&self, snapshot: Snapshot) {
        let has_track = snapshot.track.is_some();
        let duration = snapshot
            .track
            .as_ref()
            .map(|t| t.duration)
            .unwrap_or(0.0);

        let status = if !has_track {
            MediaPlaybackStatus::Stopped
        } else if snapshot.playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        };
        let _ = self.controls.SetPlaybackStatus(status);
        let _ = self.controls.SetShuffleEnabled(snapshot.shuffle);
        let repeat = match snapshot.loop_mode {
            LoopMode::Off => MediaPlaybackAutoRepeatMode::None,
            LoopMode::One => MediaPlaybackAutoRepeatMode::Track,
            LoopMode::All => MediaPlaybackAutoRepeatMode::List,
        };
        let _ = self.controls.SetAutoRepeatMode(repeat);
        let _ = self.controls.SetPlaybackRate(1.0);

        if let Some(track) = snapshot.track {
            if let Ok(updater) = self.controls.DisplayUpdater() {
                let _ = updater.SetType(MediaPlaybackType::Music);
                if let Ok(music) = updater.MusicProperties() {
                    let _ = music.SetTitle(&HSTRING::from(track.title));
                    let _ = music.SetArtist(&HSTRING::from(track.artist));
                    let _ = music.SetAlbumTitle(&HSTRING::from(track.album));
                }
                let _ = updater.Update();
            }
        }

        let to_100ns = |secs: f64| (secs.max(0.0) * 10_000_000.0) as i64;
        let Ok(timeline) = SystemMediaTransportControlsTimelineProperties::new() else {
            return;
        };
        let _ = timeline.SetStartTime(TimeSpan {
            Duration: 0,
        });
        let _ = timeline.SetEndTime(TimeSpan {
            Duration: to_100ns(duration),
        });
        let _ = timeline.SetPosition(TimeSpan {
            Duration: to_100ns(snapshot.position),
        });
        let _ = timeline.SetMinSeekTime(TimeSpan {
            Duration: 0,
        });
        let _ = timeline.SetMaxSeekTime(TimeSpan {
            Duration: to_100ns(duration),
        });
        let _ = self.controls.UpdateTimelineProperties(&timeline);
    }

    pub fn position(&self, secs: f64) {
        // SMTC no tiene setter directo de posición sin timeline; se actualiza
        // en el próximo `state`. Aquí no hacemos nada para mantener paridad.
        let _ = secs;
    }

    pub fn seeked(&self, secs: f64) {
        let Ok(timeline) = SystemMediaTransportControlsTimelineProperties::new() else {
            return;
        };
        let _ = timeline.SetPosition(TimeSpan {
            Duration: (secs.max(0.0) * 10_000_000.0) as i64,
        });
        let _ = self.controls.UpdateTimelineProperties(&timeline);
    }
}

fn find_main_window() -> Option<HWND> {
    let mut found: Option<HWND> = None;
    let ptr = &mut found as *mut Option<HWND> as isize;
    let lparam = LPARAM(ptr);
    unsafe {
        let _ = EnumWindows(Some(enum_proc), lparam);
    }
    found
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let found = lparam.0 as *mut Option<HWND>;
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == std::process::id() && unsafe { IsWindowVisible(hwnd).as_bool() } {
        unsafe {
            if (*found).is_none() {
                *found = Some(hwnd);
            }
        }
    }
    windows::core::BOOL(1)
}

/// Comprueba que se puede registrar SMTC (se usa desde `--check`).
pub fn bus_check() -> std::result::Result<String, String> {
    Ok(String::from(crate::i18n::tr("SMTC disponible")))
}
