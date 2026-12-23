//! Reproductor de música personalizable en Rust.
//!
//! Tecnologías:
//! - `egui` / `eframe`: interfaz inmediata, fácil de restilizar.
//! - `rodio`: salida de audio.
//! - `symphonia`: decodificación de MP3, OGG/Vorbis, FLAC, WAV y AAC.
//! - `lofty`: lectura de metadatos y portadas incrustadas.
//!
//! Personalización:
//! - Colores, tamaños y redondeos: `CustomTheme` (`CustomTheme::dark`,
//!   `CustomTheme::light` o crea el tuyo propio).
//! - Distribución de los widgets: `App::ui_custom`.

// Integración con el escritorio: MPRIS en Linux/Unix, SMTC en Windows.
#[cfg(unix)]
mod mpris;
#[cfg(windows)]
#[path = "smtc.rs"]
mod mpris;
#[cfg(not(any(unix, windows)))]
#[path = "smtc_stub.rs"]
mod mpris;
// Discord Rich Presence va por el socket IPC de Discord de escritorio.
mod discord;
// Letras sincronizadas (LRCLIB) y registro de errores en archivo.
mod logfile;
mod lyrics;
// Mini-reproductor en la bandeja del sistema.
#[cfg(any(unix, windows))]
mod tray;
#[cfg(not(any(unix, windows)))]
#[path = "tray_stub.rs"]
mod tray;
mod ui;
// YouTube Music necesita yt-dlp, un binario externo.
mod yt;
// Textos de la interfaz en español e inglés.
pub mod i18n;

use eframe::egui;
use egui::{Align2, Color32, FontId, Sense, Vec2};
use global_hotkey::hotkey::{Code, HotKey};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use lofty::prelude::*;
use rodio::{OutputStream, OutputStreamHandle, Sink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::Decoder;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, Track};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;
use symphonia::default::{get_codecs, get_probe};

/// Extensiones que intentamos cargar.
const SUPPORTED_EXTENSIONS: [&str; 8] = ["mp3", "ogg", "oga", "flac", "wav", "m4a", "aac", "wma"];

// ---------------------------------------------------------------------------
// Tema personalizable
// ---------------------------------------------------------------------------

/// Colores y dimensiones del reproductor.
///
/// Cambia estos campos para restilizar toda la aplicación; tras crear tu propio
/// tema, pásalo a `App::set_theme` o edítalo en vivo desde la interfaz.
#[derive(Clone, Copy, Debug)]
pub struct CustomTheme {
    /// Fondo de la ventana.
    pub background: Color32,
    /// Fondo de las tarjetas.
    pub card_background: Color32,
    /// Texto principal.
    pub text: Color32,
    /// Texto secundario.
    pub text_secondary: Color32,
    /// Color de acento (reproducción, barra de progreso).
    pub accent: Color32,
    /// Segundo color del degradado (portadas y cabecera).
    pub accent_secondary: Color32,
    /// Fondo de la barra superior y del panel lateral.
    pub surface: Color32,
    /// Color de respaldo de la portada.
    pub cover_fallback: Color32,
    /// Lado de la portada de la cabecera, en píxeles.
    pub cover_size: f32,
    /// Alto de cada fila de las listas, en píxeles.
    pub row_height: f32,
    /// Espaciado general.
    pub spacing: f32,
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self::dark()
    }
}

impl CustomTheme {
    /// Tema oscuro.
    pub fn dark() -> Self {
        Self {
            background: Color32::from_rgb(12, 14, 21),
            card_background: Color32::from_rgb(26, 30, 43),
            text: Color32::from_rgb(238, 240, 248),
            text_secondary: Color32::from_rgb(140, 146, 168),
            accent: Color32::from_rgb(139, 124, 246),
            accent_secondary: Color32::from_rgb(232, 121, 185),
            surface: Color32::from_rgb(19, 22, 32),
            cover_fallback: Color32::from_rgb(60, 64, 86),
            cover_size: 130.0,
            row_height: 46.0,
            spacing: 12.0,
        }
    }

    /// Tema claro.
    pub fn light() -> Self {
        Self {
            background: Color32::from_rgb(244, 245, 250),
            card_background: Color32::from_rgb(255, 255, 255),
            text: Color32::from_rgb(23, 26, 36),
            text_secondary: Color32::from_rgb(74, 79, 102),
            accent: Color32::from_rgb(109, 91, 208),
            accent_secondary: Color32::from_rgb(212, 87, 143),
            surface: Color32::from_rgb(255, 255, 255),
            cover_fallback: Color32::from_rgb(217, 220, 232),
            cover_size: 130.0,
            row_height: 46.0,
            spacing: 12.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Apariencia: temas base, colores de acento, densidad y ajustes guardados
// ---------------------------------------------------------------------------

/// Tema base: define fondos, textos y el color de respaldo de las portadas.
/// El color de acento se elige aparte, así que cualquier tema combina con
/// cualquier paleta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    Light,
    Oled,
    Sepia,
    Midnight,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 5] = [
        ThemeKind::Dark,
        ThemeKind::Light,
        ThemeKind::Oled,
        ThemeKind::Sepia,
        ThemeKind::Midnight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Dark => crate::i18n::tr("Oscuro"),
            ThemeKind::Light => crate::i18n::tr("Claro"),
            ThemeKind::Oled => "OLED",
            ThemeKind::Sepia => crate::i18n::tr("Sepia"),
            ThemeKind::Midnight => crate::i18n::tr("Medianoche"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
            ThemeKind::Oled => "oled",
            ThemeKind::Sepia => "sepia",
            ThemeKind::Midnight => "midnight",
        }
    }

    fn from_key(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == value)
    }

    /// Temas de fondo claro: los acentos se oscurecen para mantener contraste.
    pub fn is_light(self) -> bool {
        matches!(self, ThemeKind::Light | ThemeKind::Sepia)
    }

    /// Colores base del tema, sin acento ni densidad.
    fn base(self) -> CustomTheme {
        match self {
            ThemeKind::Light => CustomTheme::light(),
            ThemeKind::Oled => CustomTheme {
                background: Color32::from_rgb(0, 0, 0),
                surface: Color32::from_rgb(6, 7, 11),
                card_background: Color32::from_rgb(16, 18, 24),
                text: Color32::from_rgb(240, 242, 250),
                text_secondary: Color32::from_rgb(128, 134, 156),
                cover_fallback: Color32::from_rgb(34, 36, 48),
                ..CustomTheme::dark()
            },
            ThemeKind::Sepia => CustomTheme {
                background: Color32::from_rgb(246, 238, 226),
                surface: Color32::from_rgb(252, 247, 238),
                card_background: Color32::from_rgb(255, 255, 255),
                text: Color32::from_rgb(58, 44, 32),
                text_secondary: Color32::from_rgb(138, 118, 96),
                cover_fallback: Color32::from_rgb(226, 213, 193),
                ..CustomTheme::light()
            },
            ThemeKind::Midnight => CustomTheme {
                background: Color32::from_rgb(7, 13, 28),
                surface: Color32::from_rgb(10, 18, 36),
                card_background: Color32::from_rgb(16, 26, 48),
                text: Color32::from_rgb(232, 238, 252),
                text_secondary: Color32::from_rgb(140, 158, 190),
                cover_fallback: Color32::from_rgb(40, 54, 84),
                ..CustomTheme::dark()
            },
            _ => CustomTheme::dark(),
        }
        // cover_size, row_height y spacing los fija theme_from() según la
        // densidad elegida; aquí quedan los valores por defecto.
    }
}

/// Paleta de acento: color principal y su pareja para degradados.
/// Las parejas giran 25–40° en la rueda de color para que el degradado y el
/// segundo botón se sientan de la misma familia.
pub struct Accent {
    pub name: &'static str,
    pub accent: (u8, u8, u8),
    pub secondary: (u8, u8, u8),
}

pub const ACCENTS: [Accent; 7] = [
    Accent {
        name: "Violeta",
        accent: (139, 124, 246),
        secondary: (232, 121, 185),
    },
    Accent {
        name: "Cian",
        accent: (34, 196, 214),
        secondary: (91, 141, 246),
    },
    Accent {
        name: "Menta",
        accent: (46, 204, 138),
        secondary: (140, 214, 74),
    },
    Accent {
        name: "Ámbar",
        accent: (245, 166, 35),
        secondary: (242, 109, 61),
    },
    Accent {
        name: "Coral",
        accent: (255, 107, 129),
        secondary: (255, 158, 100),
    },
    Accent {
        name: "Azul",
        accent: (76, 125, 255),
        secondary: (110, 231, 249),
    },
    Accent {
        name: "Magenta",
        accent: (217, 70, 239),
        secondary: (236, 72, 153),
    },
];

/// Densidad de la interfaz: tamaño de portada, alto de fila y espaciado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Density {
    Compact,
    Normal,
    Wide,
}

impl Density {
    pub const ALL: [Density; 3] = [Density::Compact, Density::Normal, Density::Wide];

    pub fn label(self) -> &'static str {
        match self {
            Density::Compact => crate::i18n::tr("Compacto"),
            Density::Normal => crate::i18n::tr("Normal"),
            Density::Wide => crate::i18n::tr("Amplio"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Density::Compact => "compact",
            Density::Normal => "normal",
            Density::Wide => "wide",
        }
    }

    fn from_key(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|density| density.key() == value)
    }

    /// (portada, alto de fila, espaciado)
    fn metrics(self) -> (f32, f32, f32) {
        match self {
            Density::Compact => (104.0, 38.0, 8.0),
            Density::Normal => (130.0, 46.0, 12.0),
            Density::Wide => (158.0, 54.0, 16.0),
        }
    }
}

/// Versión de la app, tomada de `Cargo.toml`.
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Nombre de esta entrega.
const APP_CODENAME: &str = "Deimos";

/// Tarjeta del tablero de Inicio. El orden, la visibilidad y el ancho se
/// guardan en `settings.txt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeWidget {
    Continue,
    Recent,
    Top,
    Playlists,
    Albums,
    Artists,
    Stats,
    Queue,
    Search,
}

impl HomeWidget {
    /// Todas las tarjetas, en el orden por defecto.
    pub const ALL: [HomeWidget; 9] = [
        HomeWidget::Continue,
        HomeWidget::Recent,
        HomeWidget::Top,
        HomeWidget::Playlists,
        HomeWidget::Albums,
        HomeWidget::Artists,
        HomeWidget::Stats,
        HomeWidget::Queue,
        HomeWidget::Search,
    ];

    fn key(self) -> &'static str {
        match self {
            HomeWidget::Continue => "continue",
            HomeWidget::Recent => "recent",
            HomeWidget::Top => "top",
            HomeWidget::Playlists => "playlists",
            HomeWidget::Albums => "albums",
            HomeWidget::Artists => "artists",
            HomeWidget::Stats => "stats",
            HomeWidget::Queue => "queue",
            HomeWidget::Search => "search",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|widget| widget.key() == key)
    }

    pub fn title(self) -> &'static str {
        match self {
            HomeWidget::Continue => crate::i18n::tr("Continuar escuchando"),
            HomeWidget::Recent => crate::i18n::tr("Recién agregadas"),
            HomeWidget::Top => crate::i18n::tr("Más escuchadas"),
            HomeWidget::Playlists => crate::i18n::tr("Tus playlists"),
            HomeWidget::Albums => crate::i18n::tr("Álbumes"),
            HomeWidget::Artists => crate::i18n::tr("Artistas"),
            HomeWidget::Stats => crate::i18n::tr("Estadísticas"),
            HomeWidget::Queue => crate::i18n::tr("Cola actual"),
            HomeWidget::Search => crate::i18n::tr("Búsqueda rápida"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            HomeWidget::Continue => Icon::History,
            HomeWidget::Recent => Icon::Plus,
            HomeWidget::Top => Icon::Trend,
            HomeWidget::Playlists => Icon::Playlist,
            HomeWidget::Albums => Icon::Disc,
            HomeWidget::Artists => Icon::Person,
            HomeWidget::Stats => Icon::Chart,
            HomeWidget::Queue => Icon::Queue,
            HomeWidget::Search => Icon::Search,
        }
    }

    /// Sección a la que lleva «Ver todo», si tiene una.
    fn view(self) -> Option<View> {
        match self {
            HomeWidget::Recent | HomeWidget::Top => Some(View::Library),
            HomeWidget::Albums => Some(View::Albums),
            HomeWidget::Artists => Some(View::Artists),
            HomeWidget::Queue => Some(View::Queue),
            HomeWidget::Continue => Some(View::History),
            HomeWidget::Playlists | HomeWidget::Stats | HomeWidget::Search => None,
        }
    }
}

/// Aviso al terminar un escaneo con pistas nuevas. Si viene de una carpeta
/// vigilada lo dice así; si no, cuenta las canciones añadidas.
fn scan_notice(added: usize, watched: bool) -> String {
    if watched {
        crate::i18n::trf("{added} {} en Carpetas vigiladas", &[crate::i18n::Arg::Pos(&(if added == 1 {
                crate::i18n::tr("pista nueva")
            } else {
                crate::i18n::tr("pistas nuevas")
            })), crate::i18n::Arg::Named("added", &(added))])
    } else {
        crate::i18n::trf("{added} {}", &[crate::i18n::Arg::Pos(&(if added == 1 {
                crate::i18n::tr("canción añadida")
            } else {
                crate::i18n::tr("canciones añadidas")
            })), crate::i18n::Arg::Named("added", &(added))])
    }
}

/// Posición en la biblioteca de la pista con esa ruta.
fn library_index_of(library: &[LibraryEntry], path: &Path) -> Option<usize> {
    library.iter().position(|entry| entry.path == path)
}

/// Qué hace `Esc` según el estado de la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EscapeAction {
    /// Sale de pantalla completa.
    LeaveFullscreen,
    /// Cierra la vista «Ahora suena».
    CloseNowPlaying,
    /// No hay nada que cerrar.
    None,
}

/// `Esc` sale primero de pantalla completa y luego cierra «Ahora suena».
fn escape_action(fullscreen: bool, now_playing: bool) -> EscapeAction {
    if fullscreen {
        EscapeAction::LeaveFullscreen
    } else if now_playing {
        EscapeAction::CloseNowPlaying
    } else {
        EscapeAction::None
    }
}

/// Ajustes de apariencia guardados en `settings.txt`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub kind: ThemeKind,
    pub accent: usize,
    pub density: Density,
    /// Posición y tamaño de la ventana guardados (x, y, ancho, alto).
    pub window: Option<(f32, f32, f32, f32)>,
    /// Foto usada como fondo del panel central (`None` = color del tema).
    pub background: Option<String>,
    /// Opacidad de la foto de fondo (0.05 – 1.0).
    pub background_opacity: f32,
    /// Usar los colores de la foto como tema (fondo y acentos).
    pub image_theme: bool,
    /// Escala de la interfaz (1.0 = 100 %).
    pub scale: f32,
    /// Desactivar animaciones y transiciones.
    pub reduce_motion: bool,
    /// Tarjetas de Inicio: (widget, visible, ancho completo).
    pub home_widgets: Vec<(HomeWidget, bool, bool)>,
    /// Carpetas que APOLO vuelve a escanear solas cada 30 s y al arrancar.
    pub watched_folders: Vec<String>,
    /// Mostrar la cola lateral en la vista «Ahora suena».
    pub now_queue: bool,
    /// Al vigilar una carpeta, escanear también sus subcarpetas.
    pub watch_subfolders: bool,
    /// Idioma elegido en Apariencia (`None` = según el idioma del sistema).
    pub lang: Option<Lang>,
}

/// Idioma de la interfaz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    pub fn label(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
        }
    }

    fn from_key(value: &str) -> Option<Lang> {
        match value {
            "es" => Some(Lang::Es),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            kind: ThemeKind::Dark,
            accent: 0,
            density: Density::Normal,
            window: None,
            background: None,
            background_opacity: 0.35,
            image_theme: false,
            scale: 1.0,
            reduce_motion: false,
            home_widgets: HomeWidget::ALL
                .iter()
                .map(|widget| (*widget, true, false))
                .collect(),
            watched_folders: Vec::new(),
            now_queue: true,
            watch_subfolders: true,
            lang: None,
        }
    }
}

/// Mezcla un color con blanco: aclara sin desaturar, ideal para los
/// degradados de los temas claros.
pub fn tint(color: Color32, amount: f32) -> Color32 {
    let mix = |channel: u8| {
        let value = channel as f32 + (255.0 - channel as f32) * amount.clamp(0.0, 1.0);
        value.round().clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(mix(color.r()), mix(color.g()), mix(color.b()))
}

/// Luminancia relativa de un color (WCAG 2.1).
pub fn relative_luminance(color: Color32) -> f32 {
    fn channel(value: u8) -> f32 {
        let value = value as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// Contraste entre dos colores, de 1:1 a 21:1.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (light, dark) = {
        let (la, lb) = (relative_luminance(a), relative_luminance(b));
        if la >= lb {
            (la, lb)
        } else {
            (lb, la)
        }
    };
    (light + 0.05) / (dark + 0.05)
}

/// Oscurece o aclara `fg` lo justo para alcanzar `min` de contraste sobre `bg`.
pub fn ensure_contrast(fg: Color32, bg: Color32, min: f32) -> Color32 {
    if contrast_ratio(fg, bg) >= min {
        return fg;
    }
    let target = if relative_luminance(bg) > 0.35 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    let mix = |amount: f32| {
        let blend = |from: u8, to: u8| {
            (from as f32 + (to as f32 - from as f32) * amount)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Color32::from_rgb(
            blend(fg.r(), target.r()),
            blend(fg.g(), target.g()),
            blend(fg.b(), target.b()),
        )
    };
    // Búsqueda binaria del primer tono que cumple: conserva el color original
    // tanto como sea posible.
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..12 {
        let mid = 0.5 * (low + high);
        if contrast_ratio(mix(mid), bg) >= min {
            high = mid;
        } else {
            low = mid;
        }
    }
    mix(high)
}

/// Color de texto legible encima de un relleno (botones y píldoras de acento).
pub fn ink_on(fill: Color32) -> Color32 {
    let light = Color32::from_rgb(250, 250, 255);
    let dark = Color32::from_rgb(18, 16, 28);
    if contrast_ratio(light, fill) >= contrast_ratio(dark, fill) {
        light
    } else {
        dark
    }
}

/// Garantiza el contraste AA del texto y el acento sobre todos los fondos del
/// tema (ventana, superficie y tarjetas).
fn enforce_theme_contrast(mut theme: CustomTheme) -> CustomTheme {
    for bg in [theme.background, theme.surface, theme.card_background] {
        theme.text = ensure_contrast(theme.text, bg, 7.0);
        theme.text_secondary = ensure_contrast(theme.text_secondary, bg, 4.5);
        theme.accent = ensure_contrast(theme.accent, bg, 4.5);
    }
    theme
}

/// Tema final: base del tema + paleta de acento + densidad.
pub fn theme_from(kind: ThemeKind, accent: usize, density: Density) -> CustomTheme {
    let palette = &ACCENTS[accent.min(ACCENTS.len() - 1)];
    let tone = |rgb: (u8, u8, u8), factor: f32| {
        Color32::from_rgb(
            (rgb.0 as f32 * factor).round() as u8,
            (rgb.1 as f32 * factor).round() as u8,
            (rgb.2 as f32 * factor).round() as u8,
        )
    };
    let (factor, secondary_factor) = if kind.is_light() {
        (0.70, 0.76)
    } else {
        (1.0, 1.0)
    };

    let mut theme = kind.base();
    theme.accent = tone(palette.accent, factor);
    theme.accent_secondary = tone(palette.secondary, secondary_factor);
    let (cover, row, spacing) = density.metrics();
    theme.cover_size = cover;
    theme.row_height = row;
    theme.spacing = spacing;
    enforce_theme_contrast(theme)
}

// ---------------------------------------------------------------------------
// Tema a partir de la foto de fondo
// ---------------------------------------------------------------------------

/// Colores que aporta la foto: su matiz general, para tintar los fondos, y el
/// de sus dos colores más vivos, para el acento y el degradado.
#[derive(Clone, Copy, Debug)]
pub struct ImagePalette {
    pub hue: f32,
    pub saturation: f32,
    pub accent: Option<(f32, f32)>,
    pub secondary: Option<(f32, f32)>,
}

/// Convierte un color a (matiz en grados, saturación, valor).
fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let hue = hue.rem_euclid(360.0);
    let saturation = if max <= f32::EPSILON {
        0.0
    } else {
        delta / max
    };
    (hue, saturation, max)
}

/// Color a partir de matiz, saturación y valor (todos 0–1 salvo el matiz).
pub fn hsv_color(hue: f32, saturation: f32, value: f32) -> Color32 {
    let hue = hue.rem_euclid(360.0);
    let value = value.clamp(0.0, 1.0);
    let saturation = saturation.clamp(0.0, 1.0);
    let c = value * saturation;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = value - c;
    let (r, g, b) = match hue {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}

/// Colores para el fondo de «Ahora suena» a partir de la portada:
/// `(arriba, abajo, acento)`. Usa el tono dominante de la imagen y lo
/// oscurece para que el texto claro se lea encima; si la portada es gris,
/// usa su gris.
pub fn np_palette(image: &image::DynamicImage) -> (Color32, Color32, Color32) {
    let small = image.thumbnail_exact(48, 48).to_rgb8();
    let mut buckets = [(0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32); 12];
    let mut sum = [0.0_f32; 3];
    let mut count = 0.0_f32;
    for pixel in small.pixels() {
        let (hue, saturation, value) = rgb_to_hsv(pixel[0], pixel[1], pixel[2]);
        for (slot, channel) in sum.iter_mut().zip(pixel.0) {
            *slot += channel as f32;
        }
        count += 1.0;
        // Los negros, los blancos y los grises no dan tono.
        if value < 0.10 || saturation < 0.12 {
            continue;
        }
        let weight = saturation * value;
        let bucket = &mut buckets[((hue / 30.0) as usize).min(11)];
        bucket.0 += weight;
        bucket.1 += pixel[0] as f32 * weight;
        bucket.2 += pixel[1] as f32 * weight;
        bucket.3 += pixel[2] as f32 * weight;
    }
    let count = count.max(1.0);
    let (mean_hue, mean_saturation, _) = rgb_to_hsv(
        (sum[0] / count).round() as u8,
        (sum[1] / count).round() as u8,
        (sum[2] / count).round() as u8,
    );
    let best = buckets
        .iter()
        .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let (hue, saturation) = match best {
        Some(bucket) if bucket.0 > 0.0 => {
            let (hue, saturation, _) = rgb_to_hsv(
                (bucket.1 / bucket.0).round() as u8,
                (bucket.2 / bucket.0).round() as u8,
                (bucket.3 / bucket.0).round() as u8,
            );
            (hue, saturation)
        }
        _ => (mean_hue, mean_saturation),
    };
    let top = hsv_color(hue, (saturation * 0.85).clamp(0.0, 0.85), 0.36);
    let bottom = hsv_color(hue, (saturation * 0.65).clamp(0.0, 0.70), 0.07);
    let accent = hsv_color(hue, saturation.clamp(0.55, 1.0), 0.88);
    (top, bottom, accent)
}

/// Analiza la foto (reducida a 96×96) y devuelve sus colores principales.
/// `None` si el archivo no se puede abrir.
pub fn image_palette(path: &str) -> Option<ImagePalette> {
    let image = image::open(Path::new(path)).ok()?;
    let small = image.thumbnail_exact(96, 96).to_rgb8();
    // Cada franja de 30° guarda el peso (saturación × brillo) y la suma de
    // los colores que caen en ella.
    let mut buckets = [(0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32); 12];
    let mut total = [0.0_f32; 4];
    for pixel in small.pixels() {
        let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
        let (hue, saturation, value) = rgb_to_hsv(r, g, b);
        total[0] += r as f32;
        total[1] += g as f32;
        total[2] += b as f32;
        total[3] += 1.0;
        // Los negros, los blancos y los grises no aportan color de acento.
        if value < 0.15 || value > 0.97 || saturation < 0.15 {
            continue;
        }
        let weight = saturation * value;
        let bucket = &mut buckets[((hue / 30.0) as usize).min(11)];
        bucket.0 += weight;
        bucket.1 += r as f32 * weight;
        bucket.2 += g as f32 * weight;
        bucket.3 += b as f32 * weight;
    }

    let count = total[3].max(1.0);
    let mean = (
        (total[0] / count).round() as u8,
        (total[1] / count).round() as u8,
        (total[2] / count).round() as u8,
    );
    let (hue, saturation, _) = rgb_to_hsv(mean.0, mean.1, mean.2);

    let mut order: Vec<usize> = (0..12).filter(|&index| buckets[index].0 > 0.0).collect();
    order.sort_by(|a, b| {
        buckets[*b]
            .0
            .partial_cmp(&buckets[*a].0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let color_of = |index: usize| -> Option<(f32, f32)> {
        let (weight, r, g, b) = buckets[index];
        if weight <= 0.0 {
            return None;
        }
        let (hue, saturation, _) = rgb_to_hsv(
            (r / weight).round() as u8,
            (g / weight).round() as u8,
            (b / weight).round() as u8,
        );
        Some((hue, saturation))
    };

    let accent = order.first().and_then(|&index| color_of(index));
    let secondary = accent.and_then(|(accent_hue, _)| {
        order.iter().copied().find_map(|index| {
            let (hue, saturation) = color_of(index)?;
            let distance = (hue - accent_hue).abs();
            let distance = distance.min(360.0 - distance);
            (distance >= 60.0).then_some((hue, saturation))
        })
    });

    Some(ImagePalette {
        hue,
        saturation,
        accent,
        secondary,
    })
}

/// Aplica los colores de la foto al tema: fondos con su matiz y acentos con
/// sus colores más vivos. El texto no cambia, para no perder contraste.
pub fn apply_image_palette(
    mut theme: CustomTheme,
    palette: Option<ImagePalette>,
    kind: ThemeKind,
) -> CustomTheme {
    let Some(palette) = palette else {
        return theme;
    };
    let light = kind.is_light();

    if let Some((hue, saturation)) = palette.accent {
        theme.accent = if light {
            hsv_color(hue, saturation.max(0.55), 0.60)
        } else {
            hsv_color(hue, saturation.max(0.60), 0.86)
        };
    }
    theme.accent_secondary = match palette.secondary.or(palette.accent) {
        Some((hue, saturation)) => {
            let hue = if palette.secondary.is_some() {
                hue
            } else {
                hue + 35.0
            };
            if light {
                hsv_color(hue, saturation.max(0.45), 0.55)
            } else {
                hsv_color(hue, saturation.max(0.45), 0.78)
            }
        }
        None => theme.accent_secondary,
    };

    let (hue, saturation) = (palette.hue, palette.saturation);
    if light {
        theme.background = hsv_color(hue, saturation * 0.20, 0.97);
        theme.surface = hsv_color(hue, saturation * 0.16, 0.99);
        theme.card_background = hsv_color(hue, saturation * 0.10, 1.0);
        theme.cover_fallback = hsv_color(hue, saturation * 0.18, 0.88);
    } else {
        theme.background = hsv_color(hue, saturation * 0.55, 0.07);
        theme.surface = hsv_color(hue, saturation * 0.50, 0.10);
        theme.card_background = hsv_color(hue, saturation * 0.45, 0.14);
        theme.cover_fallback = hsv_color(hue, saturation * 0.35, 0.26);
    }
    enforce_theme_contrast(theme)
}

fn settings_file() -> PathBuf {
    data_dir().join("settings.txt")
}

/// `theme=`, `accent=`, `density=`, `window=x,y,ancho,alto` y
/// `folders=carpeta1|carpeta2` (carpetas vigiladas).
fn load_settings_at(path: &Path) -> Settings {
    let mut settings = Settings::default();
    for line in read_lines(path) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "theme" => {
                if let Some(kind) = ThemeKind::from_key(value) {
                    settings.kind = kind;
                }
            }
            "accent" => {
                if let Ok(index) = value.parse::<usize>() {
                    settings.accent = index.min(ACCENTS.len() - 1);
                }
            }
            "density" => {
                if let Some(density) = Density::from_key(value) {
                    settings.density = density;
                }
            }
            "lang" => {
                settings.lang = Lang::from_key(value);
            }
            "scale" => {
                if let Ok(percent) = value.parse::<f32>() {
                    settings.scale = (percent / 100.0).clamp(0.9, 1.5);
                }
            }
            "reduce_motion" => {
                settings.reduce_motion = value == "1" || value.eq_ignore_ascii_case("true");
            }
            "window" => {
                let parts: Vec<f32> = value
                    .split(',')
                    .filter_map(|part| part.trim().parse::<f32>().ok())
                    .collect();
                if parts.len() == 4 && parts[2] > 0.0 && parts[3] > 0.0 {
                    settings.window = Some((parts[0], parts[1], parts[2], parts[3]));
                }
            }
            "background" => {
                if value.is_empty() {
                    settings.background = None;
                } else {
                    settings.background = Some(value.to_string());
                }
            }
            "background_opacity" => {
                if let Ok(percent) = value.parse::<f32>() {
                    settings.background_opacity = (percent / 100.0).clamp(0.05, 1.0);
                }
            }
            "theme_image" => {
                settings.image_theme = value == "1" || value.eq_ignore_ascii_case("true");
            }
            "home" => {
                // `clave:visible:ancho`, separados por comas. Los widgets que
                // falten se añaden al final, para no perder tarjetas nuevas.
                let mut list: Vec<(HomeWidget, bool, bool)> = Vec::new();
                for part in value.split(',') {
                    let mut fields = part.split(':');
                    let Some(widget) = fields.next().and_then(HomeWidget::from_key) else {
                        continue;
                    };
                    if list.iter().any(|(known, _, _)| *known == widget) {
                        continue;
                    }
                    let visible = fields
                        .next()
                        .map(|flag| flag.trim() != "0")
                        .unwrap_or(true);
                    let wide = fields
                        .next()
                        .map(|flag| flag.trim() == "1")
                        .unwrap_or(false);
                    list.push((widget, visible, wide));
                }
                for widget in HomeWidget::ALL {
                    if !list.iter().any(|(known, _, _)| *known == widget) {
                        list.push((widget, true, false));
                    }
                }
                settings.home_widgets = list;
            }
            "folders" => {
                settings.watched_folders = value
                    .split('|')
                    .map(|part| part.trim())
                    .filter(|part| !part.is_empty())
                    .map(String::from)
                    .collect();
            }
            "now_queue" => {
                settings.now_queue = value != "0" && !value.eq_ignore_ascii_case("false");
            }
            "watch_subfolders" => {
                settings.watch_subfolders = value != "0" && !value.eq_ignore_ascii_case("false");
            }
            _ => {}
        }
    }
    settings
}

fn load_settings() -> Settings {
    load_settings_at(&settings_file())
}

fn save_settings_at(path: &Path, settings: &Settings) {
    let mut lines = vec![
        format!("theme={}", settings.kind.key()),
        format!("accent={}", settings.accent.min(ACCENTS.len() - 1)),
        format!("density={}", settings.density.key()),
        format!("scale={:.0}", settings.scale.clamp(0.9, 1.5) * 100.0),
    ];
    if let Some(lang) = settings.lang {
        lines.push(format!("lang={}", lang.key()));
    }
    if settings.reduce_motion {
        lines.push(String::from("reduce_motion=1"));
    }
    if let Some((x, y, width, height)) = settings.window {
        lines.push(format!("window={x:.0},{y:.0},{width:.0},{height:.0}"));
    }
    let home: Vec<String> = settings
        .home_widgets
        .iter()
        .map(|(widget, visible, wide)| {
            format!(
                "{}:{}:{}",
                widget.key(),
                if *visible { 1 } else { 0 },
                if *wide { 1 } else { 0 }
            )
        })
        .collect();
    lines.push(format!("home={}", home.join(",")));
    if !settings.watched_folders.is_empty() {
        lines.push(format!("folders={}", settings.watched_folders.join("|")));
    }
    lines.push(format!(
        "now_queue={}",
        if settings.now_queue { 1 } else { 0 }
    ));
    lines.push(format!(
        "watch_subfolders={}",
        if settings.watch_subfolders { 1 } else { 0 }
    ));
    if let Some(background) = &settings.background {
        lines.push(format!("background={background}"));
        lines.push(format!(
            "background_opacity={:.0}",
            settings.background_opacity.clamp(0.05, 1.0) * 100.0
        ));
        if settings.image_theme {
            lines.push(String::from("theme_image=1"));
        }
    }
    write_lines(path, &lines);
}

fn save_settings(settings: &Settings) {
    save_settings_at(&settings_file(), settings);
}

// ---------------------------------------------------------------------------
// Temas guardados por el usuario
// ---------------------------------------------------------------------------

/// Un tema que el usuario ha guardado (apariencia completa + foto opcional).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedTheme {
    pub name: String,
    pub kind: ThemeKind,
    pub accent: usize,
    pub density: Density,
    pub background: Option<String>,
    pub background_opacity: f32,
    pub image_theme: bool,
}

fn themes_file() -> PathBuf {
    data_dir().join("themes.txt")
}

fn load_themes_at(path: &Path) -> Vec<SavedTheme> {
    let content = std::fs::read_to_string(path).unwrap_or_default();
    let mut themes = Vec::new();
    // Los bloques se separan por líneas en blanco.
    for block in content.split("\n\n") {
        let mut name = None;
        let mut kind = ThemeKind::Dark;
        let mut accent = 0usize;
        let mut density = Density::Normal;
        let mut background = None;
        let mut background_opacity = 0.35f32;
        let mut image_theme = false;
        let mut has_any = false;
        for line in block.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "name" => {
                    name = Some(value.to_string());
                    has_any = true;
                }
                "kind" => {
                    if let Some(parsed) = ThemeKind::from_key(value) {
                        kind = parsed;
                    }
                }
                "accent" => {
                    if let Ok(index) = value.parse::<usize>() {
                        accent = index.min(ACCENTS.len() - 1);
                    }
                }
                "density" => {
                    if let Some(parsed) = Density::from_key(value) {
                        density = parsed;
                    }
                }
                "background" => {
                    if value.is_empty() {
                        background = None;
                    } else {
                        background = Some(value.to_string());
                    }
                }
                "background_opacity" => {
                    if let Ok(percent) = value.parse::<f32>() {
                        background_opacity = (percent / 100.0).clamp(0.05, 1.0);
                    }
                }
                "theme_image" => {
                    image_theme = value == "1" || value.eq_ignore_ascii_case("true");
                }
                _ => {}
            }
        }
        if !has_any {
            continue;
        }
        let Some(name) = name else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        themes.push(SavedTheme {
            name,
            kind,
            accent,
            density,
            background,
            background_opacity,
            image_theme,
        });
    }
    themes
}

fn load_themes() -> Vec<SavedTheme> {
    load_themes_at(&themes_file())
}

fn save_themes_at(path: &Path, themes: &[SavedTheme]) {
    let mut blocks = Vec::new();
    for theme in themes {
        let mut lines = vec![
            format!("name={}", theme.name),
            format!("kind={}", theme.kind.key()),
            format!("accent={}", theme.accent.min(ACCENTS.len() - 1)),
            format!("density={}", theme.density.key()),
        ];
        if let Some(background) = &theme.background {
            lines.push(format!("background={background}"));
        } else {
            lines.push(String::from("background="));
        }
        lines.push(format!(
            "background_opacity={:.0}",
            theme.background_opacity.clamp(0.05, 1.0) * 100.0
        ));
        if theme.image_theme {
            lines.push(String::from("theme_image=1"));
        } else {
            lines.push(String::from("theme_image=0"));
        }
        blocks.push(lines.join("\n"));
    }
    let content = blocks.join("\n\n");
    let _ = std::fs::write(path, content);
}

fn save_themes(themes: &[SavedTheme]) {
    save_themes_at(&themes_file(), themes);
}

// ---------------------------------------------------------------------------
// Biblioteca
// ---------------------------------------------------------------------------

/// Pista con metadatos y posible portada incrustada.
#[derive(Clone, Debug)]
pub struct LibraryEntry {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: f64,
    pub cover: Option<Vec<u8>>,
    /// Identificador del vídeo si la pista vino de YouTube Music.
    pub yt_id: Option<String>,
}

/// Título y artista guardados junto a la pista (`<pista>.meta`), útiles para
/// descargas de YouTube que no traen etiquetas dentro del archivo.
// ---------------------------------------------------------------------------
// Veces que se ha escuchado cada pista (para la pestaña de Inicio)
// ---------------------------------------------------------------------------

fn stats_file() -> PathBuf {
    data_dir().join("stats.txt")
}

/// Escuchas guardadas: veces y segundos por pista.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayStats {
    pub counts: std::collections::HashMap<String, u64>,
    pub seconds: std::collections::HashMap<String, u64>,
}

/// Formato actual `veces|segundos|ruta`; el antiguo `veces|ruta` se sigue
/// leyendo con los segundos a cero.
fn load_plays_at(path: &Path) -> PlayStats {
    let mut stats = PlayStats::default();
    for line in read_lines(path) {
        let mut fields = line.splitn(3, '|');
        let Some(first) = fields.next() else {
            continue;
        };
        let Ok(count) = first.trim().parse::<u64>() else {
            continue;
        };
        if count == 0 {
            continue;
        }
        let second = fields.next().unwrap_or_default().trim();
        let (seconds, track) = match fields.next() {
            Some(track) => (second.parse::<u64>().unwrap_or(0), track.trim()),
            None => (0, second),
        };
        if track.is_empty() {
            continue;
        }
        stats.counts.insert(track.to_string(), count);
        if seconds > 0 {
            stats.seconds.insert(track.to_string(), seconds);
        }
    }
    stats
}

fn save_plays_at(path: &Path, stats: &PlayStats) {
    let mut entries: Vec<(&String, &u64)> = stats
        .counts
        .iter()
        .filter(|(_, count)| **count > 0)
        .collect();
    entries.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let lines: Vec<String> = entries
        .into_iter()
        .map(|(track, count)| {
            let seconds = stats.seconds.get(track).copied().unwrap_or(0);
            format!("{count}|{seconds}|{track}")
        })
        .collect();
    write_lines(path, &lines);
}

fn load_plays() -> PlayStats {
    load_plays_at(&stats_file())
}

fn favorites_file() -> PathBuf {
    data_dir().join("favorites.txt")
}

fn load_favorites() -> std::collections::HashSet<PathBuf> {
    let mut set = std::collections::HashSet::new();
    for line in read_lines(&favorites_file()) {
        let path = line.trim();
        if !path.is_empty() {
            set.insert(PathBuf::from(path));
        }
    }
    set
}

fn save_favorites(favorites: &std::collections::HashSet<PathBuf>) {
    let mut entries: Vec<String> = favorites.iter().map(|p| p.to_string_lossy().to_string()).collect();
    entries.sort();
    write_lines(&favorites_file(), &entries);
}

/// Letras escritas en las etiquetas del archivo (por ejemplo ID3 USLT).
fn embedded_lyrics(entry: &LibraryEntry) -> Option<lyrics::Lyrics> {
    let tagged = lofty::read_from_path(&entry.path).ok()?;
    let tag = tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())?;
    for key in [lofty::tag::ItemKey::Lyrics, lofty::tag::ItemKey::UnsyncLyrics] {
        if let Some(value) = tag.get_string(key) {
            let found = lyrics::parse(value);
            if found.has_text() {
                return Some(found);
            }
        }
    }
    None
}

fn write_basic_tags(
    path: &Path,
    title: &str,
    artist: &str,
    album: &str,
    cover: Option<&[u8]>,
) -> Result<(), String> {
    use std::fs::OpenOptions;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let mut tagged = lofty::file::BoundTaggedFile::read_from(
        file,
        lofty::config::ParseOptions::new(),
    )
    .map_err(|e| e.to_string())?;
    if tagged.first_tag_mut().is_none() {
        let tag = lofty::tag::Tag::new(tagged.file_type().primary_tag_type());
        tagged.insert_tag(tag);
    }
    if let Some(tag) = tagged.first_tag_mut() {
        tag.insert_text(lofty::tag::ItemKey::TrackTitle, title.to_string());
        tag.insert_text(lofty::tag::ItemKey::TrackArtist, artist.to_string());
        tag.insert_text(lofty::tag::ItemKey::AlbumTitle, album.to_string());
        if let Some(bytes) = cover {
            tag.remove_picture_type(lofty::picture::PictureType::CoverFront);
            let picture = lofty::picture::Picture::unchecked(bytes.to_vec())
                .pic_type(lofty::picture::PictureType::CoverFront)
                .build();
            tag.push_picture(picture);
        }
    }
    tagged
        .save(lofty::config::WriteOptions::default())
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn save_plays(stats: &PlayStats) {
    save_plays_at(&stats_file(), stats);
}

fn surprise_file() -> PathBuf {
    data_dir().join("surprise.txt")
}

fn load_surprise_seen() -> std::collections::HashMap<String, i64> {
    let mut map = std::collections::HashMap::new();
    for line in read_lines(&surprise_file()) {
        let Some((stamp, path)) = line.split_once('|') else {
            continue;
        };
        let Ok(stamp) = stamp.trim().parse::<i64>() else {
            continue;
        };
        let path = path.trim();
        if !path.is_empty() {
            map.insert(path.to_string(), stamp);
        }
    }
    map
}

fn save_surprise_seen(map: &std::collections::HashMap<String, i64>) {
    let mut entries: Vec<(&String, &i64)> = map.iter().collect();
    entries.sort_by(|a, b| b.1.cmp(a.1));
    let lines: Vec<String> = entries
        .into_iter()
        .map(|(path, stamp)| format!("{stamp}|{path}"))
        .collect();
    write_lines(&surprise_file(), &lines);
}

fn daily_mix_file() -> PathBuf {
    data_dir().join("daily_mix.txt")
}

/// Lee el mix del día guardado: (fecha YYYYMMDD, [rutas]).
fn load_daily_mix() -> (String, Vec<PathBuf>) {
    let mut date = String::new();
    let mut paths = Vec::new();
    for line in read_lines(&daily_mix_file()) {
        if line.starts_with("date=") {
            date = line.trim_start_matches("date=").to_string();
        } else if !line.trim().is_empty() {
            paths.push(PathBuf::from(line.trim()));
        }
    }
    (date, paths)
}

fn save_daily_mix(date: &str, paths: &[PathBuf]) {
    let mut lines = vec![format!("date={date}")];
    for p in paths {
        lines.push(p.to_string_lossy().to_string());
    }
    write_lines(&daily_mix_file(), &lines);
}

fn history_file() -> PathBuf {
    data_dir().join("history.txt")
}

/// Últimas reproducciones como `segundos_unix|ruta`, de la más vieja a la nueva.
fn load_history_at(path: &Path) -> Vec<(i64, PathBuf)> {
    let mut entries = Vec::new();
    for line in read_lines(path) {
        let Some((stamp, track)) = line.split_once('|') else {
            continue;
        };
        let Ok(stamp) = stamp.trim().parse::<i64>() else {
            continue;
        };
        let track = track.trim();
        if track.is_empty() {
            continue;
        }
        entries.push((stamp, PathBuf::from(track)));
    }
    entries
}

fn save_history_at(path: &Path, entries: &[(i64, PathBuf)]) {
    let lines: Vec<String> = entries
        .iter()
        .map(|(stamp, track)| format!("{stamp}|{}", track.to_string_lossy()))
        .collect();
    write_lines(path, &lines);
}

fn load_history() -> Vec<(i64, PathBuf)> {
    load_history_at(&history_file())
}

fn save_history(entries: &[(i64, PathBuf)]) {
    save_history_at(&history_file(), entries);
}

fn read_sidecar_meta(path: &Path) -> Option<(String, String)> {
    let text = std::fs::read_to_string(path.with_extension("meta")).ok()?;
    let mut lines = text.lines();
    let title = lines.next()?.trim().to_string();
    let artist = lines.next().unwrap_or("").trim().to_string();
    if title.is_empty() {
        None
    } else {
        Some((title, artist))
    }
}

fn write_sidecar_meta(path: &Path, title: &str, artist: &str) {
    let _ = std::fs::write(
        path.with_extension("meta"),
        format!("{}\n{}\n", title.trim(), artist.trim()),
    );
}

fn metadata_from_path(path: &Path) -> Option<LibraryEntry> {
    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged.primary_tag();

    let sidecar = read_sidecar_meta(path);
    let title = tag
        .and_then(|t| t.title())
        .map(|v| v.to_string())
        .or_else(|| sidecar.as_ref().map(|(title, _)| title.clone()));
    let artist = tag
        .and_then(|t| t.artist())
        .map(|v| v.to_string())
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            sidecar
                .as_ref()
                .map(|(_, artist)| artist.clone())
                .filter(|value| !value.trim().is_empty())
        });
    let album = tag.and_then(|t| t.album()).map(|v| v.to_string());
    let mut cover = tag
        .and_then(|t| t.pictures().first())
        .map(|p| p.data().to_vec());

    // Carátula en archivo aparte (miniaturas de YouTube).
    if cover.is_none() {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let candidate = path.with_extension(ext);
            if let Ok(bytes) = std::fs::read(&candidate) {
                if !bytes.is_empty() {
                    cover = Some(bytes);
                    break;
                }
            }
        }
    }

    let file_stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from(crate::i18n::tr("Sin título")));

    Some(LibraryEntry {
        path: path.to_path_buf(),
        title: title.filter(|t| !t.is_empty()).unwrap_or(file_stem),
        artist: artist.filter(|a| !a.is_empty()).unwrap_or_else(|| String::from(crate::i18n::tr("Desconocido"))),
        album: album.unwrap_or_default(),
        duration_secs: tagged.properties().duration().as_secs_f64(),
        cover,
        yt_id: None,
    })
}

/// Recorre `dir` en profundidad y devuelve los archivos de audio admitidos.
fn discover_tracks(dir: &Path, out: &mut Vec<PathBuf>) {
    discover_tracks_in(dir, true, out);
}

/// Recorre `dir` y devuelve los archivos de audio admitidos. Con `subfolders`
/// en `false` solo mira la propia carpeta, sin entrar en subcarpetas.
fn discover_tracks_in(dir: &Path, subfolders: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if subfolders {
                discover_tracks_in(&path, true, out);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| SUPPORTED_EXTENSIONS.contains(&e.to_lowercase().as_str()))
            .unwrap_or(false)
        {
            out.push(path);
        }
    }
}

// -- Copia de seguridad (zip) ------------------------------------------------

/// Archivos de datos que entran en la copia de seguridad.
const BACKUP_FILES: [&str; 8] = [
    "library.txt",
    "playlists.txt",
    "queue.txt",
    "settings.txt",
    "audio.txt",
    "favorites.txt",
    "stats.txt",
    "history.txt",
];

/// Copia de seguridad por defecto en la carpeta de datos.
fn backup_default_path() -> PathBuf {
    data_dir().join("apolo-copia.zip")
}

/// Un nombre dentro del zip solo vale si es uno de los archivos de datos o una
/// letra dentro de `lyrics/`, sin rutas que se escapen de la carpeta.
fn backup_entry_allowed(name: &str) -> bool {
    if name.is_empty()
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.contains(':')
        || name.contains("..")
        || name.contains('\\')
    {
        return false;
    }
    if BACKUP_FILES.contains(&name) {
        return true;
    }
    match name.strip_prefix("lyrics/") {
        Some(rest) => !rest.is_empty() && !rest.contains('/'),
        None => false,
    }
}

/// Crea un zip con los archivos de datos y las letras de `data_dir`.
fn export_backup_zip(zip_path: &Path, data_dir: &Path) -> Result<usize, String> {
    use std::io::Write;
    if let Some(parent) = zip_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| crate::i18n::trf("no se pudo crear la carpeta: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
        }
    }
    let file = std::fs::File::create(zip_path)
        .map_err(|e| crate::i18n::trf("no se pudo crear la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut count = 0usize;
    for name in BACKUP_FILES {
        let Ok(bytes) = std::fs::read(data_dir.join(name)) else {
            continue;
        };
        zip.start_file(name, options)
            .map_err(|e| crate::i18n::trf("no se pudo escribir la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
        zip.write_all(&bytes)
            .map_err(|e| crate::i18n::trf("no se pudo escribir la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
        count += 1;
    }
    let lyrics_dir = data_dir.join("lyrics");
    if let Ok(entries) = std::fs::read_dir(&lyrics_dir) {
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| entry.file_name().to_str().map(String::from))
            .collect();
        names.sort();
        for name in names {
            let inner = format!("lyrics/{name}");
            if !backup_entry_allowed(&inner) {
                continue;
            }
            let Ok(bytes) = std::fs::read(lyrics_dir.join(&name)) else {
                continue;
            };
            zip.start_file(&inner, options)
                .map_err(|e| crate::i18n::trf("no se pudo escribir la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
            zip.write_all(&bytes)
                .map_err(|e| crate::i18n::trf("no se pudo escribir la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
            count += 1;
        }
    }
    zip.finish()
        .map_err(|e| crate::i18n::trf("no se pudo cerrar la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    Ok(count)
}

/// Lee un zip de copia y escribe en `data_dir` solo los archivos permitidos.
fn import_backup_zip(zip_path: &Path, data_dir: &Path) -> Result<usize, String> {
    use std::io::Read;
    let file = std::fs::File::open(zip_path)
        .map_err(|e| crate::i18n::trf("no se pudo abrir la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| crate::i18n::trf("la copia no es un zip válido: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    std::fs::create_dir_all(data_dir)
        .map_err(|e| crate::i18n::trf("no se pudo crear la carpeta de datos: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    let mut count = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| crate::i18n::trf("no se pudo leer la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|e| crate::i18n::trf("no se pudo leer la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?
            .into_owned();
        if !backup_entry_allowed(&name) {
            continue;
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| crate::i18n::trf("no se pudo leer la copia: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
        let target = data_dir.join(&name);
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&target, &bytes)
            .map_err(|e| crate::i18n::trf("no se pudo escribir {name}: {e}", &[crate::i18n::Arg::Named("name", &(name)), crate::i18n::Arg::Named("e", &(e))]))?;
        count += 1;
    }
    if count == 0 {
        return Err(String::from(crate::i18n::tr("la copia no tiene datos de APOLO que importar")));
    }
    Ok(count)
}

// -- Carátulas automáticas (iTunes Search API) ------------------------------

/// URL de búsqueda en la API pública de iTunes (no necesita clave).
fn itunes_search_url(title: &str, artist: &str) -> String {
    let term = format!("{} {}", title.trim(), artist.trim());
    format!(
        "https://itunes.apple.com/search?term={}&media=music&entity=song&limit=5",
        urlencode(term.trim())
    )
}

/// Saca la URL de la carátula de la primera pista de una respuesta de iTunes,
/// a 600 px en vez de la miniatura de 100 px.
fn parse_itunes_artwork(json: &str) -> Option<String> {
    let needle = "\"artworkUrl100\"";
    let start = json.find(needle)? + needle.len();
    let rest = json[start..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    let raw = &rest[..end];
    if raw.is_empty() {
        return None;
    }
    let url = raw.replace("\\/", "/").replace("\\u0026", "&");
    let big = url.replace("100x100bb", "600x600bb");
    Some(if big != url { big } else { url })
}

/// Pide una URL y devuelve el cuerpo en bytes si la respuesta es buena.
fn http_get_bytes(url: &str) -> Option<Vec<u8>> {
    let agent = format!(
        "APOLO/{} (https://github.com/osiris13345/apolo)",
        APP_VERSION
    );
    let output = std::process::Command::new("curl")
        .args([
            "-sS", "-L", "--fail", "--max-time", "15", "-A", &agent, url,
        ])
        .output()
        .ok()?;
    if output.status.success() && !output.stdout.is_empty() {
        return Some(output.stdout);
    }
    // Windows suele traer curl, pero si falta se usa PowerShell.
    #[cfg(windows)]
    {
        let temp = std::env::temp_dir().join(format!("apolo-caratula-{}.img", std::process::id()));
        let script = format!(
            "Invoke-WebRequest -UseBasicParsing -Uri '{}' -TimeoutSec 15 -OutFile '{}'",
            url.replace('\'', "''"),
            temp.display()
        );
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output()
            .ok()?;
        let bytes = if output.status.success() {
            std::fs::read(&temp).ok()
        } else {
            None
        };
        let _ = std::fs::remove_file(&temp);
        if let Some(bytes) = bytes {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

/// Busca en iTunes por título y artista y devuelve los bytes de la carátula.
fn fetch_itunes_cover(title: &str, artist: &str) -> Result<Vec<u8>, String> {
    let url = itunes_search_url(title, artist);
    let json = http_get_bytes(&url)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .ok_or_else(|| String::from(crate::i18n::tr("no se pudo consultar iTunes (¿sin conexión?)")))?;
    let art = parse_itunes_artwork(&json)
        .ok_or_else(|| String::from(crate::i18n::tr("iTunes no encontró una carátula para esta pista.")))?;
    let bytes = http_get_bytes(&art)
        .ok_or_else(|| String::from(crate::i18n::tr("no se pudo descargar la carátula.")))?;
    if bytes.is_empty() {
        return Err(String::from(crate::i18n::tr("la carátula descargada está vacía.")));
    }
    Ok(bytes)
}

/// Guarda la carátula en `<pista>.jpg`, junto al archivo de audio.
fn write_cover_sidecar(track: &Path, bytes: &[u8]) -> bool {
    !bytes.is_empty() && std::fs::write(track.with_extension("jpg"), bytes).is_ok()
}

/// Pistas de la biblioteca que no tienen carátula.
fn cover_targets(library: &[LibraryEntry]) -> Vec<usize> {
    library
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.cover.is_none())
        .map(|(index, _)| index)
        .collect()
}

// ---------------------------------------------------------------------------
// Iconos vectoriales y animaciones
// ---------------------------------------------------------------------------

/// Iconos dibujados con la API de pintura de egui: se ven nítidos a cualquier
/// tamaño y no dependen de la fuente de emoji del sistema.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Icon {
    Play,
    Pause,
    Prev,
    Next,
    Stop,
    Shuffle,
    RepeatAll,
    RepeatOne,
    RepeatOff,
    Plus,
    Trash,
    Library,
    Queue,
    YouTube,
    Folder,
    Volume,
    Sun,
    Search,
    MusicNote,
    ArrowUp,
    ArrowDown,
    Disc,
    Person,
    Sliders,
    Home,
    History,
    Trend,
    Chart,
    Playlist,
}

impl Icon {
    fn from_loop(mode: LoopMode) -> Self {
        match mode {
            LoopMode::Off => Icon::RepeatOff,
            LoopMode::All => Icon::RepeatAll,
            LoopMode::One => Icon::RepeatOne,
        }
    }
}

/// Punto relativo (0..1) dentro del rectángulo del icono.
fn ip(rect: egui::Rect, x: f32, y: f32) -> egui::Pos2 {
    egui::pos2(rect.left() + rect.width() * x, rect.top() + rect.height() * y)
}

fn arrow_head(
    painter: &egui::Painter,
    tip: egui::Pos2,
    direction: Vec2,
    size: f32,
    stroke: egui::Stroke,
) {
    let dir = direction.normalized();
    let normal = Vec2::new(-dir.y, dir.x);
    painter.line_segment([tip, tip - dir * size + normal * size * 0.55], stroke);
    painter.line_segment([tip, tip - dir * size - normal * size * 0.55], stroke);
}

fn paint_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: Color32) {
    let stroke = egui::Stroke::new((rect.width() * 0.10).clamp(1.3, 2.6), color);
    let fill = |points: Vec<egui::Pos2>| {
        painter.add(egui::Shape::convex_polygon(
            points,
            color,
            egui::Stroke::NONE,
        ));
    };
    let bar = |x0: f32, x1: f32, y0: f32, y1: f32, radius: f32| {
        painter.rect_filled(
            egui::Rect::from_min_max(ip(rect, x0, y0), ip(rect, x1, y1)),
            rect.width() * radius,
            color,
        );
    };

    match icon {
        Icon::Play => fill(vec![
            ip(rect, 0.32, 0.19),
            ip(rect, 0.32, 0.81),
            ip(rect, 0.84, 0.50),
        ]),
        Icon::Pause => {
            bar(0.30, 0.45, 0.20, 0.80, 0.06);
            bar(0.55, 0.70, 0.20, 0.80, 0.06);
        }
        Icon::Prev => {
            fill(vec![
                ip(rect, 0.76, 0.19),
                ip(rect, 0.76, 0.81),
                ip(rect, 0.26, 0.50),
            ]);
            bar(0.18, 0.26, 0.20, 0.80, 0.04);
        }
        Icon::Next => {
            fill(vec![
                ip(rect, 0.24, 0.19),
                ip(rect, 0.24, 0.81),
                ip(rect, 0.74, 0.50),
            ]);
            bar(0.74, 0.82, 0.20, 0.80, 0.04);
        }
        Icon::Stop => bar(0.27, 0.73, 0.27, 0.73, 0.10),
        Icon::Shuffle => {
            // Cruce limpio y cabezas grandes: a 17 px la flecha tiene que
            // leerse como flecha y no como una «x».
            painter.line_segment([ip(rect, 0.10, 0.32), ip(rect, 0.72, 0.68)], stroke);
            painter.line_segment([ip(rect, 0.10, 0.68), ip(rect, 0.72, 0.32)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.90, 0.80),
                Vec2::new(1.0, 0.60),
                rect.width() * 0.30,
                stroke,
            );
            arrow_head(
                painter,
                ip(rect, 0.90, 0.20),
                Vec2::new(1.0, -0.60),
                rect.width() * 0.30,
                stroke,
            );
        }
        Icon::RepeatAll | Icon::RepeatOne | Icon::RepeatOff => {
            // Dos flechas horizontales: el bucle se lee mejor a 20 px que con
            // conectores verticales, que parecían los eslabones de una cadena.
            painter.line_segment([ip(rect, 0.22, 0.36), ip(rect, 0.70, 0.36)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.84, 0.36),
                Vec2::new(1.0, 0.0),
                rect.width() * 0.20,
                stroke,
            );
            painter.line_segment([ip(rect, 0.78, 0.64), ip(rect, 0.30, 0.64)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.16, 0.64),
                Vec2::new(-1.0, 0.0),
                rect.width() * 0.20,
                stroke,
            );
            if icon == Icon::RepeatOne {
                painter.circle_stroke(
                    ip(rect, 0.50, 0.50),
                    rect.width() * 0.15,
                    egui::Stroke::new(stroke.width * 0.72, color),
                );
                painter.text(
                    ip(rect, 0.50, 0.50),
                    Align2::CENTER_CENTER,
                    "1",
                    FontId::proportional(rect.width() * 0.22),
                    color,
                );
            }
        }
        Icon::Home => {
            painter.line_segment([ip(rect, 0.14, 0.46), ip(rect, 0.50, 0.16)], stroke);
            painter.line_segment([ip(rect, 0.50, 0.16), ip(rect, 0.86, 0.46)], stroke);
            painter.line_segment([ip(rect, 0.24, 0.42), ip(rect, 0.24, 0.84)], stroke);
            painter.line_segment([ip(rect, 0.24, 0.84), ip(rect, 0.76, 0.84)], stroke);
            painter.line_segment([ip(rect, 0.76, 0.84), ip(rect, 0.76, 0.42)], stroke);
            // Puerta: a 16 px deja claro que es una casa y no una flecha.
            painter.rect_stroke(
                egui::Rect::from_min_max(ip(rect, 0.42, 0.58), ip(rect, 0.58, 0.84)),
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Plus => {
            painter.line_segment([ip(rect, 0.50, 0.24), ip(rect, 0.50, 0.76)], stroke);
            painter.line_segment([ip(rect, 0.24, 0.50), ip(rect, 0.76, 0.50)], stroke);
        }
        Icon::Trash => {
            painter.line_segment([ip(rect, 0.22, 0.30), ip(rect, 0.78, 0.30)], stroke);
            bar(0.38, 0.46, 0.20, 0.29, 0.02);
            painter.line_segment([ip(rect, 0.32, 0.36), ip(rect, 0.37, 0.82)], stroke);
            painter.line_segment([ip(rect, 0.68, 0.36), ip(rect, 0.63, 0.82)], stroke);
            painter.line_segment([ip(rect, 0.37, 0.82), ip(rect, 0.63, 0.82)], stroke);
        }
        Icon::Library => {
            // Tres lomos sobre un estante: se distingue de la cola a 16 px.
            bar(0.16, 0.29, 0.26, 0.78, 0.03);
            bar(0.36, 0.49, 0.15, 0.78, 0.03);
            bar(0.56, 0.69, 0.30, 0.78, 0.03);
            painter.line_segment([ip(rect, 0.12, 0.86), ip(rect, 0.84, 0.86)], stroke);
        }
        Icon::Queue => {
            for y in [0.26_f32, 0.50, 0.74] {
                painter.line_segment([ip(rect, 0.14, y), ip(rect, 0.66, y)], stroke);
                painter.circle_filled(ip(rect, 0.84, y), rect.width() * 0.05, color);
            }
        }
        Icon::YouTube => {
            let box_rect = egui::Rect::from_min_max(ip(rect, 0.10, 0.22), ip(rect, 0.90, 0.78));
            painter.rect_stroke(
                box_rect,
                egui::CornerRadius::same((rect.width() * 0.18) as u8),
                stroke,
                egui::StrokeKind::Inside,
            );
            fill(vec![
                ip(rect, 0.42, 0.36),
                ip(rect, 0.42, 0.64),
                ip(rect, 0.64, 0.50),
            ]);
        }
        Icon::Folder => fill(vec![
            ip(rect, 0.12, 0.28),
            ip(rect, 0.42, 0.28),
            ip(rect, 0.50, 0.40),
            ip(rect, 0.88, 0.40),
            ip(rect, 0.88, 0.74),
            ip(rect, 0.12, 0.74),
        ]),
        Icon::Volume => {
            // Altavoz más grueso y ondas algo más separadas: a 16 px ya no se
            // queda en un punto.
            fill(vec![
                ip(rect, 0.12, 0.38),
                ip(rect, 0.30, 0.38),
                ip(rect, 0.48, 0.18),
                ip(rect, 0.48, 0.82),
                ip(rect, 0.30, 0.62),
                ip(rect, 0.12, 0.62),
            ]);
            painter.line_segment([ip(rect, 0.58, 0.34), ip(rect, 0.68, 0.50)], stroke);
            painter.line_segment([ip(rect, 0.68, 0.50), ip(rect, 0.58, 0.66)], stroke);
            painter.line_segment([ip(rect, 0.70, 0.26), ip(rect, 0.82, 0.50)], stroke);
            painter.line_segment([ip(rect, 0.82, 0.50), ip(rect, 0.70, 0.74)], stroke);
        }
        Icon::Sun => {
            painter.circle_stroke(rect.center(), rect.width() * 0.20, stroke);
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::TAU / 8.0;
                let dir = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment(
                    [rect.center() + dir * (rect.width() * 0.32), rect.center() + dir * (rect.width() * 0.46)],
                    stroke,
                );
            }
        }
        Icon::Search => {
            painter.circle_stroke(ip(rect, 0.44, 0.42), rect.width() * 0.24, stroke);
            painter.line_segment([ip(rect, 0.62, 0.60), ip(rect, 0.84, 0.82)], stroke);
        }
        Icon::MusicNote => {
            painter.circle_filled(ip(rect, 0.36, 0.72), rect.width() * 0.16, color);
            painter.line_segment([ip(rect, 0.50, 0.72), ip(rect, 0.50, 0.26)], stroke);
            painter.line_segment([ip(rect, 0.50, 0.28), ip(rect, 0.80, 0.38)], stroke);
        }
        Icon::ArrowUp => {
            painter.line_segment([ip(rect, 0.50, 0.82), ip(rect, 0.50, 0.34)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.50, 0.24),
                Vec2::new(0.0, -1.0),
                rect.width() * 0.22,
                stroke,
            );
        }
        Icon::ArrowDown => {
            painter.line_segment([ip(rect, 0.50, 0.18), ip(rect, 0.50, 0.66)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.50, 0.76),
                Vec2::new(0.0, 1.0),
                rect.width() * 0.22,
                stroke,
            );
        }
        Icon::Disc => {
            painter.circle_stroke(rect.center(), rect.width() * 0.36, stroke);
            painter.circle_stroke(rect.center(), rect.width() * 0.12, stroke);
            painter.circle_filled(rect.center(), rect.width() * 0.04, color);
        }
        Icon::Person => {
            painter.circle_stroke(ip(rect, 0.50, 0.31), rect.width() * 0.16, stroke);
            // Semicírculo de hombros centrado: antes solo se veía el lado
            // izquierdo del arco y parecía un gancho.
            let mut arc = Vec::new();
            for step in 0..=16 {
                let angle = (196.0 + 9.25 * step as f32).to_radians();
                arc.push(egui::pos2(
                    ip(rect, 0.50, 0.84).x + rect.width() * 0.30 * angle.cos(),
                    ip(rect, 0.50, 0.84).y + rect.height() * 0.30 * angle.sin(),
                ));
            }
            painter.add(egui::Shape::line(arc, stroke));
        }
        Icon::History => {
            painter.circle_stroke(rect.center(), rect.width() * 0.36, stroke);
            fill(vec![
                ip(rect, 0.46, 0.35),
                ip(rect, 0.46, 0.65),
                ip(rect, 0.68, 0.50),
            ]);
        }
        Icon::Trend => {
            painter.line_segment([ip(rect, 0.10, 0.72), ip(rect, 0.38, 0.44)], stroke);
            painter.line_segment([ip(rect, 0.38, 0.44), ip(rect, 0.55, 0.61)], stroke);
            painter.line_segment([ip(rect, 0.55, 0.61), ip(rect, 0.86, 0.30)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.90, 0.24),
                Vec2::new(1.0, -0.9),
                rect.width() * 0.20,
                stroke,
            );
        }
        Icon::Chart => {
            painter.line_segment([ip(rect, 0.10, 0.86), ip(rect, 0.90, 0.86)], stroke);
            bar(0.24, 0.36, 0.56, 0.86, 0.03);
            bar(0.44, 0.56, 0.36, 0.86, 0.03);
            bar(0.64, 0.76, 0.48, 0.86, 0.03);
        }
        Icon::Playlist => {
            painter.line_segment([ip(rect, 0.10, 0.28), ip(rect, 0.66, 0.28)], stroke);
            painter.line_segment([ip(rect, 0.10, 0.50), ip(rect, 0.66, 0.50)], stroke);
            painter.circle_filled(ip(rect, 0.28, 0.78), rect.width() * 0.10, color);
            painter.line_segment([ip(rect, 0.38, 0.78), ip(rect, 0.38, 0.30)], stroke);
            painter.line_segment([ip(rect, 0.38, 0.30), ip(rect, 0.56, 0.36)], stroke);
        }
        Icon::Sliders => {
            // Ajustes: tres raíles con su mando. La paleta anterior (un círculo
            // con tres puntos) se leía como una cara sonriente a 20 px.
            for (y, x) in [(0.26_f32, 0.68_f32), (0.50, 0.38), (0.74, 0.60)] {
                painter.line_segment([ip(rect, 0.12, y), ip(rect, 0.88, y)], stroke);
                painter.circle_filled(ip(rect, x, y), rect.width() * 0.11, color);
            }
        }
    }
}

/// Botón de icono con animación de hover: halo, escala suave y tooltip.
/// Nombre accesible de los controles que se dibujan a mano.
///
/// egui solo describe sus widgets nativos: un rectángulo con `Sense::click()`
/// pintado con `painter` llega al lector de pantalla sin nombre. Estos métodos
/// rellenan la información que consume AccessKit.
pub(crate) trait Accessible {
    /// Control con nombre y rol de botón.
    fn a11y(self, label: impl ToString) -> Self;
    /// Igual, marcando si está activo (navegación, aleatorio, repetir…).
    fn a11y_selected(self, label: impl ToString, selected: bool) -> Self;
    /// Barra de progreso o volumen: valor entre 0 y 1.
    fn a11y_slider(self, label: impl ToString, value: f64) -> Self;
}

impl Accessible for egui::Response {
    fn a11y(self, label: impl ToString) -> Self {
        let label = label.to_string();
        self.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label)
        });
        self
    }

    fn a11y_selected(self, label: impl ToString, selected: bool) -> Self {
        let label = label.to_string();
        self.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &label)
        });
        self
    }

    fn a11y_slider(self, label: impl ToString, value: f64) -> Self {
        let label = label.to_string();
        self.widget_info(|| egui::WidgetInfo::slider(true, value.clamp(0.0, 1.0), &label));
        self
    }
}

/// Anillo de foco del teclado alrededor de un control redondo.
fn paint_focus_circle(ui: &egui::Ui, rect: egui::Rect, response: &egui::Response, color: Color32) {
    if response.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            rect.width() * 0.58,
            egui::Stroke::new(2.0_f32, color),
        );
    }
}

/// Duración de una animación: cero si el usuario pidió reducir el movimiento.
pub(crate) fn motion(ui: &egui::Ui, seconds: f32) -> f32 {
    if ui.style().animation_time <= 0.0 {
        0.0
    } else {
        seconds
    }
}

fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    size: f32,
    color: Color32,
    active: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    paint_icon_button(ui, rect, &response, icon, color, active);
    paint_focus_circle(ui, rect, &response, color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botón de icono en un rectángulo fijo: para filas donde los botones tienen
/// tamaños distintos y hay que centrarlos a mano (transporte).
fn icon_button_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: egui::Id,
    icon: Icon,
    color: Color32,
    active: bool,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    paint_icon_button(ui, rect, &response, icon, color, active);
    paint_focus_circle(ui, rect, &response, color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_icon_button(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: &egui::Response,
    icon: Icon,
    color: Color32,
    active: bool,
) {
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.12));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let halo = if active { 0.22 } else { 0.13 * hover };
        if halo > 0.01 {
            painter.circle_filled(rect.center(), rect.width() * 0.56, color.gamma_multiply(halo));
        }
        let scale = 1.0 + 0.08 * hover;
        let inner = egui::Rect::from_center_size(
            rect.center(),
            Vec2::splat(rect.width() * 0.60 * scale),
        );
        paint_icon(painter, inner, icon, color);
    }
}

/// Botón principal redondo (play/pausa) con halo que crece al pasar el ratón.
fn play_button(ui: &mut egui::Ui, playing: bool, accent: Color32, ink: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    paint_play_button(ui, rect, &response, playing, accent, ink);
    paint_focus_circle(ui, rect, &response, accent);
    if playing {
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Play/pausa en un rectángulo fijo, para centrarlo a mano con el resto del
/// transporte.
fn play_button_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: egui::Id,
    playing: bool,
    accent: Color32,
    ink: Color32,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    paint_play_button(ui, rect, &response, playing, accent, ink);
    paint_focus_circle(ui, rect, &response, accent);
    if playing {
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_play_button(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: &egui::Response,
    playing: bool,
    accent: Color32,
    ink: Color32,
) {
    let size = rect.width();
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.15));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let pulse = (ui.input(|i| i.time).sin() as f32 * 0.5 + 0.5) * if playing { 0.06 } else { 0.0 };
        let radius = size * 0.40 * (1.0 + 0.06 * hover + pulse);
        painter.circle_filled(rect.center(), radius + 4.0, accent.gamma_multiply(0.16 + 0.12 * hover));
        painter.circle_filled(rect.center(), radius, accent);
        let inner = egui::Rect::from_center_size(rect.center(), Vec2::splat(size * 0.44));
        paint_icon(
            painter,
            inner,
            if playing { Icon::Pause } else { Icon::Play },
            ink,
        );
    }
}

/// Ecualizador animado: barras que bailan mientras suena algo.
fn equalizer(ui: &mut egui::Ui, playing: bool, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(20.0, 14.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter();
    let time = ui.input(|i| i.time) as f32;
    let bars = 4;
    let gap = 2.5;
    let width = (rect.width() - gap * (bars - 1) as f32) / bars as f32;

    for i in 0..bars {
        let phase = i as f32 * 0.85;
        let level = if playing {
            0.25 + 0.75 * (0.5 + 0.5 * (time * 4.4 + phase).sin())
        } else {
            0.16
        };
        let height = rect.height() * level.clamp(0.12, 1.0);
        let x = rect.left() + i as f32 * (width + gap);
        let bar = egui::Rect::from_min_max(
            egui::pos2(x, rect.bottom() - height),
            egui::pos2(x + width, rect.bottom()),
        );
        let alpha = if playing { 1.0 } else { 0.45 };
        painter.rect_filled(bar, width * 0.5, color.gamma_multiply(alpha));
    }

    if playing {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}

// ---------------------------------------------------------------------------
// Datos guardados: biblioteca y playlists
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct Playlist {
    name: String,
    paths: Vec<PathBuf>,
}

/// Resuelve `~/…` a la carpeta personal (el resto se deja tal cual).
fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

/// Carpeta personal: `$HOME` en Unix y `%USERPROFILE%` en Windows.
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Carpeta de datos (`~/.local/share/music-player` o `%APPDATA%\music-player`).
#[cfg(not(windows))]
fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".local").join("share")))
        .unwrap_or_else(std::env::temp_dir)
        .join("music-player")
}

#[cfg(windows)]
fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join("AppData").join("Roaming")))
        .unwrap_or_else(std::env::temp_dir)
        .join("music-player")
}

/// Carpeta de configuración (`~/.config` o `%APPDATA%`).
#[cfg(not(windows))]
fn config_root() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|h| h.join(".config")))
}

#[cfg(windows)]
fn config_root() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|h| h.join("AppData").join("Roaming")))
}

fn library_file() -> PathBuf {
    data_dir().join("library.txt")
}

fn playlists_file() -> PathBuf {
    data_dir().join("playlists.txt")
}

fn read_lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .map(|line| line.trim().to_string())
                .filter(|line| !line.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn write_lines(path: &Path, lines: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    let _ = std::fs::write(path, text);
}

fn load_playlists() -> Vec<Playlist> {
    load_playlists_at(&playlists_file())
}

/// Formato de `playlists.txt`: `[Nombre]` y debajo una ruta por línea.
fn load_playlists_at(path: &Path) -> Vec<Playlist> {
    let mut playlists: Vec<Playlist> = Vec::new();
    for line in read_lines(path) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            playlists.push(Playlist {
                name: name.to_string(),
                paths: Vec::new(),
            });
        } else if let Some(playlist) = playlists.last_mut() {
            playlist.paths.push(PathBuf::from(line));
        }
    }
    playlists
}

fn save_playlists(playlists: &[Playlist]) {
    save_playlists_at(&playlists_file(), playlists);
}

fn save_playlists_at(path: &Path, playlists: &[Playlist]) {
    let mut lines = Vec::new();
    for playlist in playlists {
        lines.push(format!("[{}]", playlist.name));
        for path in &playlist.paths {
            lines.push(path.to_string_lossy().into_owned());
        }
    }
    write_lines(path, &lines);
}

/// Texto de una lista M3U a partir de las pistas de la cola.
fn m3u_text(library: &[LibraryEntry], queue: &[usize]) -> (String, usize) {
    let mut text = String::from("#EXTM3U\n");
    let mut count = 0;
    for &index in queue {
        let Some(entry) = library.get(index) else {
            continue;
        };
        let name = if entry.artist.is_empty() {
            entry.title.clone()
        } else {
            format!("{} - {}", entry.artist, entry.title)
        };
        text.push_str(&format!(
            "#EXTINF:{},{}\n{}\n",
            entry.duration_secs.round() as i64,
            name,
            entry.path.display()
        ));
        count += 1;
    }
    (text, count)
}

/// Rutas de una lista M3U; las relativas se resuelven desde `base`.
fn parse_m3u(text: &str, base: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut path = PathBuf::from(line);
        if path.is_relative() {
            if let Some(base) = base {
                path = base.join(path);
            }
        }
        paths.push(path);
    }
    paths
}

fn save_library(library: &[LibraryEntry]) {
    let lines: Vec<String> = library
        .iter()
        .map(|entry| entry.path.to_string_lossy().into_owned())
        .collect();
    write_lines(&library_file(), &lines);
}

fn queue_file() -> PathBuf {
    data_dir().join("queue.txt")
}

/// Cola guardada entre sesiones: pistas, índice y punto de escucha.
struct SavedQueue {
    paths: Vec<PathBuf>,
    position: usize,
    secs: f64,
    paused: bool,
}

/// Guarda la cola (`pos=`, `secs=`, `paused=` y una ruta por línea).
fn save_queue_at(path: &Path, queue: &SavedQueue) {
    let mut lines = vec![
        format!("pos={}", queue.position),
        format!("secs={:.3}", queue.secs.max(0.0)),
        format!("paused={}", queue.paused),
    ];
    lines.extend(queue.paths.iter().map(|p| p.to_string_lossy().into_owned()));
    write_lines(path, &lines);
}

fn save_queue(queue: &SavedQueue) {
    save_queue_at(&queue_file(), queue);
}

/// Lee la cola. Los archivos antiguos (solo `pos=`) se aceptan tal cual,
/// quedando en pausa al principio de la pista.
fn load_queue_at(path: &Path) -> SavedQueue {
    let mut queue = SavedQueue {
        paths: Vec::new(),
        position: 0,
        secs: 0.0,
        paused: true,
    };
    for line in read_lines(path) {
        if let Some(value) = line.strip_prefix("pos=") {
            queue.position = value.trim().parse().unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("secs=") {
            queue.secs = value.trim().parse().unwrap_or(0.0);
        } else if let Some(value) = line.strip_prefix("paused=") {
            queue.paused = value.trim() != "false";
        } else {
            queue.paths.push(remap_yt_path(PathBuf::from(line)));
        }
    }
    queue
}

fn load_queue() -> SavedQueue {
    load_queue_at(&queue_file())
}

/// Pasa el texto a minúsculas y sin tildes, para buscar «cancion» y encontrar
/// «Canción», o «nina» y encontrar «Niña».
pub fn normalize(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            _ => c,
        })
        .collect()
}

/// ¿La pista coincide con `needle` (ya normalizado)? Vacío significa todas.
pub fn matches_filter(needle: &str, entry: &LibraryEntry) -> bool {
    needle.is_empty()
        || normalize(&entry.title).contains(needle)
        || normalize(&entry.artist).contains(needle)
        || normalize(&entry.album).contains(needle)
}

/// Bandas del ecualizador, en Hz (de 31 Hz a 16 kHz).
pub const EQ_BANDS: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
/// Etiquetas cortas de cada banda para la interfaz.
pub const EQ_LABELS: [&str; 10] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];
/// Preajustes fijos del ecualizador.
pub const EQ_FIXED_PRESETS: [(&str, [f32; 10]); 4] = [
    ("Plano", [0.0; 10]),
    ("Graves", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, -1.0, -2.0, -2.0, -1.0]),
    ("Voz", [-4.0, -3.0, -1.0, 1.0, 3.0, 4.0, 4.0, 2.0, 1.0, 0.0]),
    ("Rock", [5.0, 4.0, 2.0, -1.0, -2.0, -1.0, 1.0, 3.0, 4.0, 5.0]),
];

/// Ajustes del ecualizador (ganancia en dB por banda).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSettings {
    pub enabled: bool,
    pub gains: [f32; 10],
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            gains: [0.0; 10],
        }
    }
}

/// Preajuste de ecualizador guardado por el usuario.
#[derive(Clone, Debug, PartialEq)]
pub struct EqPreset {
    pub name: String,
    pub gains: [f32; 10],
}

/// Guarda un preajuste propio o sustituye el de ese nombre. `false` si el
/// nombre está vacío.
fn upsert_eq_preset(presets: &mut Vec<EqPreset>, name: &str, gains: [f32; 10]) -> bool {
    let clean = name.trim().replace('|', " ");
    let clean = clean.trim();
    if clean.is_empty() {
        return false;
    }
    if let Some(existing) = presets.iter_mut().find(|preset| preset.name == clean) {
        existing.gains = gains;
    } else {
        presets.push(EqPreset {
            name: clean.to_string(),
            gains,
        });
    }
    true
}

/// Borra el preajuste en esa posición.
fn remove_eq_preset(presets: &mut Vec<EqPreset>, index: usize) -> bool {
    if index < presets.len() {
        presets.remove(index);
        true
    } else {
        false
    }
}

/// Convierte ganancias del ecualizador antiguo de 5 bandas al de 10,
/// interpolando en frecuencia logarítmica.
fn convert_eq_5_to_10(old: [f32; 5]) -> [f32; 10] {
    const OLD: [f32; 5] = [60.0, 230.0, 910.0, 3500.0, 14000.0];
    let mut out = [0.0_f32; 10];
    for (index, freq) in EQ_BANDS.iter().enumerate() {
        let f = freq.clamp(OLD[0], OLD[4]).ln();
        let mut pos = 0;
        while pos + 2 < OLD.len() && f > OLD[pos + 1].ln() {
            pos += 1;
        }
        let lo = OLD[pos].ln();
        let hi = OLD[pos + 1].ln();
        let t = ((f - lo) / (hi - lo)).clamp(0.0, 1.0);
        out[index] = old[pos] + (old[pos + 1] - old[pos]) * t;
    }
    out
}

fn audio_settings_file() -> PathBuf {
    data_dir().join("audio.txt")
}

fn load_audio_settings_at(path: &Path) -> (EqSettings, f32, bool, Vec<EqPreset>) {
    let mut eq = EqSettings::default();
    let mut crossfade = 0.0_f32;
    let mut normalize = false;
    let mut presets: Vec<EqPreset> = Vec::new();
    let mut legacy_bands = false;
    let mut has_high_band = false;
    for line in read_lines(path) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "eq" => eq.enabled = value.trim().eq_ignore_ascii_case("on"),
            "normalize" => normalize = value.trim().eq_ignore_ascii_case("on"),
            "crossfade" => crossfade = value.trim().parse().unwrap_or(0.0),
            "preset" => {
                let Some((name, rest)) = value.split_once('|') else {
                    continue;
                };
                let name = name.trim().replace('|', " ");
                let name = name.trim();
                let values: Vec<f32> = rest
                    .split(',')
                    .filter_map(|part| part.trim().parse::<f32>().ok())
                    .collect();
                if name.is_empty() || values.len() != EQ_BANDS.len() {
                    continue;
                }
                let mut gains = [0.0_f32; 10];
                for (slot, gain) in gains.iter_mut().zip(values) {
                    *slot = gain.clamp(-12.0, 12.0);
                }
                if let Some(existing) = presets.iter_mut().find(|preset| preset.name == name) {
                    existing.gains = gains;
                } else {
                    presets.push(EqPreset {
                        name: name.to_string(),
                        gains,
                    });
                }
            }
            other => {
                if let Some(index) = other.strip_prefix("band").and_then(|i| i.parse::<usize>().ok())
                {
                    if let (Some(slot), Ok(gain)) =
                        (eq.gains.get_mut(index), value.trim().parse::<f32>())
                    {
                        *slot = gain.clamp(-12.0, 12.0);
                        if index < 5 {
                            legacy_bands = true;
                        } else {
                            has_high_band = true;
                        }
                    }
                }
            }
        }
    }
    // Un archivo antiguo solo trae 5 bandas: se pasan a las 10 nuevas.
    if legacy_bands && !has_high_band {
        let mut old = [0.0_f32; 5];
        old.copy_from_slice(&eq.gains[..5]);
        eq.gains = convert_eq_5_to_10(old);
    }
    (eq, crossfade.clamp(0.0, 12.0), normalize, presets)
}

fn load_audio_settings() -> (EqSettings, f32, bool, Vec<EqPreset>) {
    load_audio_settings_at(&audio_settings_file())
}

fn save_audio_settings_at(
    path: &Path,
    eq: &EqSettings,
    crossfade: f32,
    normalize: bool,
    presets: &[EqPreset],
) {
    let mut lines = vec![
        format!("eq={}", if eq.enabled { "on" } else { "off" }),
        format!("crossfade={crossfade:.2}"),
        format!("normalize={}", if normalize { "on" } else { "off" }),
    ];
    for (index, gain) in eq.gains.iter().enumerate() {
        lines.push(format!("band{index}={gain:.2}"));
    }
    for preset in presets {
        let gains: Vec<String> = preset.gains.iter().map(|g| format!("{g:.2}")).collect();
        lines.push(format!("preset={}|{}", preset.name, gains.join(",")));
    }
    write_lines(path, &lines);
}

fn save_audio_settings(
    eq: &EqSettings,
    crossfade: f32,
    normalize: bool,
    presets: &[EqPreset],
) {
    save_audio_settings_at(&audio_settings_file(), eq, crossfade, normalize, presets)
}

/// Normalización de volumen: usa la etiqueta ReplayGain de cada pista para que
/// todas suenen a un nivel parecido. `gain` es la ganancia lineal ya calculada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormState {
    pub enabled: bool,
    pub gain: f32,
}

impl Default for NormState {
    fn default() -> Self {
        Self {
            enabled: false,
            gain: 1.0,
        }
    }
}

/// Decibelios → factor de volumen lineal.
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Lee `+2.5 dB`, `-4.20 dB` o `3` de una etiqueta ReplayGain.
pub fn parse_gain(text: &str) -> Option<f32> {
    let first = text.split_whitespace().next()?;
    let value: f32 = first.parse().ok()?;
    if (-40.0..=40.0).contains(&value) {
        Some(value)
    } else {
        None
    }
}

/// Ganancia ReplayGain de una pista (etiqueta `REPLAYGAIN_TRACK_GAIN`).
fn replay_gain_db(path: &Path) -> Option<f32> {
    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())?;
    let text = tag.get_string(lofty::tag::ItemKey::ReplayGainTrackGain)?;
    parse_gain(text)
}

// ---------------------------------------------------------------------------
// YouTube Music (a través de yt-dlp)
// ---------------------------------------------------------------------------
//
// YouTube Music no tiene API pública: la búsqueda y el audio se obtienen de
// yt-dlp, que descarga la pista a una caché local en m4a (AAC). A partir de
// ahí la pista es un archivo más y funciona el seek como en cualquier otra.

/// Resultado de una búsqueda en YouTube.
#[derive(Clone, Debug)]
struct SearchResult {
    id: String,
    title: String,
    /// Artista (o canal que publica la pista).
    channel: String,
    duration_secs: f64,
}

/// Mensajes del hilo que importa una playlist o álbum.
enum ImportMsg {
    Resolved(usize),
    /// Resultado de la pista `usize` (su posición en la lista original).
    Track(usize, Result<(SearchResult, PathBuf), String>),
    Done,
    Failed(String),
}

/// Máximo de descargas de YouTube a la vez durante una importación.
const IMPORT_MAX: usize = 3;

/// Motivo de una pista que no se descargó porque se canceló la importación.
fn import_cancelled_message() -> &'static str {
    crate::i18n::tr("importación cancelada")
}

/// `true` si se pidió cancelar la importación en curso.
fn import_cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::Relaxed)
}

/// Ordena los resultados de una importación: las descargas terminan en
/// cualquier orden, pero las pistas se añaden a la cola en el orden de la lista.
#[derive(Default)]
struct ImportOrder {
    pending: Vec<Option<Result<(SearchResult, PathBuf), String>>>,
    /// Posición de la siguiente pista que toca añadir a la cola. La lista no se
    /// recorta al añadir: así los índices que llegan después siguen encajando.
    next: usize,
}

impl ImportOrder {
    /// Prepara la importación de `total` pistas.
    fn start(&mut self, total: usize) {
        self.pending = vec![None; total];
        self.next = 0;
    }

    /// Guarda el resultado de la posición `index` y devuelve los que ya toca
    /// añadir, en orden de lista.
    fn push(
        &mut self,
        index: usize,
        result: Result<(SearchResult, PathBuf), String>,
    ) -> Vec<Result<(SearchResult, PathBuf), String>> {
        if index >= self.next && index < self.pending.len() {
            self.pending[index] = Some(result);
        }
        let mut ready = Vec::new();
        while self.next < self.pending.len() {
            match self.pending[self.next].take() {
                Some(finished) => {
                    ready.push(finished);
                    self.next += 1;
                }
                None => break,
            }
        }
        ready
    }
}

/// Reparte `list` entre hasta `workers` hilos: cada elemento se procesa una
/// vez con `work` y su resultado se entrega a `done` junto con la posición
/// original. Espera a que terminen todos antes de volver.
fn run_parallel<T, R>(
    list: Vec<T>,
    workers: usize,
    work: impl Fn(T) -> R + Send + Sync + 'static,
    done: impl Fn(usize, R) + Send + Sync + 'static,
) where
    T: Send + 'static,
    R: Send + 'static,
{
    use std::collections::VecDeque;
    use std::sync::Arc;

    let total = list.len();
    let queue = Arc::new(std::sync::Mutex::new(
        list.into_iter().enumerate().collect::<VecDeque<_>>(),
    ));
    let work = Arc::new(work);
    let done = Arc::new(done);
    let mut handles = Vec::new();
    for _ in 0..workers.max(1).min(total) {
        let queue = queue.clone();
        let work = work.clone();
        let done = done.clone();
        handles.push(std::thread::spawn(move || loop {
            let next = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
            let Some((index, item)) = next else {
                break;
            };
            let result = work(item);
            done(index, result);
        }));
    }
    for handle in handles {
        let _ = handle.join();
    }
}

fn yt_dlp_available() -> bool {
    yt::installed()
}

/// Carpeta de las pistas de YouTube (m4a). Vive en los datos del usuario y no
/// en la caché: los limpiadores de caché vacían `~/.cache` y las pistas
/// descargadas desaparecían sin querer.
fn yt_cache_dir() -> PathBuf {
    data_dir().join("yt")
}

/// Carpeta antigua de las pistas, cuando vivían en la caché.
#[cfg(not(windows))]
fn yt_legacy_cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|h| h.join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("music-player")
        .join("yt")
}

#[cfg(windows)]
fn yt_legacy_cache_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|h| h.join("AppData").join("Local")))
        .unwrap_or_else(std::env::temp_dir)
        .join("music-player")
        .join("yt")
}

/// Mueve los archivos de una carpeta a otra sin pisar los que ya existen.
fn move_files(old: &Path, new: &Path) {
    if old == new || !old.is_dir() {
        return;
    }
    if std::fs::create_dir_all(new).is_err() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(old) else {
        return;
    };
    for entry in entries.flatten() {
        let source = entry.path();
        if !source.is_file() {
            continue;
        }
        let target = new.join(entry.file_name());
        if target.exists() {
            continue;
        }
        if std::fs::rename(&source, &target).is_err() {
            let _ = std::fs::copy(&source, &target);
        }
    }
    // Si ya no queda nada, se quita la carpeta antigua.
    let _ = std::fs::remove_dir(old);
}

/// Mueve las pistas de la carpeta antigua de caché a la de datos.
fn migrate_yt_cache() {
    move_files(&yt_legacy_cache_dir(), &yt_cache_dir());
}

/// Traduce una ruta guardada de la carpeta antigua a la nueva.
fn remap_yt_path(path: PathBuf) -> PathBuf {
    if path.is_file() {
        return path;
    }
    let old = yt_legacy_cache_dir();
    if let Ok(rest) = path.strip_prefix(&old) {
        let moved = yt_cache_dir().join(rest);
        if moved.is_file() {
            return moved;
        }
    }
    path
}

fn yt_cache_path(video_id: &str) -> PathBuf {
    yt_cache_dir().join(format!("{video_id}.m4a"))
}

fn urlencode(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn yt_search(query: &str) -> Result<Vec<SearchResult>, String> {
    // La búsqueda normal de YouTube devuelve artista y duración sin tener que
    // abrir cada vídeo (la de YouTube Music los deja vacíos al listar rápido).
    let url = format!(
        "https://www.youtube.com/results?search_query={}",
        urlencode(query)
    );
    let args = vec![
        String::from("--no-warnings"),
        String::from("--flat-playlist"),
        String::from("--playlist-end"),
        String::from("40"),
        String::from("--print"),
        String::from("%(id)s|||%(title)s|||%(channel)s|||%(duration)s"),
        url,
    ];
    let output = yt::run(&args).map_err(|err| crate::i18n::trf("la búsqueda falló: {err}", &[crate::i18n::Arg::Named("err", &(err))]))?;
    Ok(parse_yt_lines(&String::from_utf8_lossy(&output.stdout)))
}

/// Quita el sufijo que YouTube añade a los canales de música («X - Topic»).
fn clean_artist(name: &str) -> String {
    let name = name.trim();
    let name = name.strip_suffix(" - Topic").unwrap_or(name).trim();
    if name == "NA" {
        String::new()
    } else {
        name.to_string()
    }
}

/// Convierte la salida `id|||título|||canal|||duración` de yt-dlp.
fn parse_yt_lines(text: &str) -> Vec<SearchResult> {
    let mut results: Vec<SearchResult> = Vec::new();
    for line in text.lines() {
        let mut parts = line.split("|||");
        let (Some(id), Some(title)) = (parts.next(), parts.next()) else {
            continue;
        };
        let channel = clean_artist(parts.next().unwrap_or(""));
        let duration = parts
            .next()
            .and_then(|value| value.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        // Los identificadores de vídeo de YouTube tienen 11 caracteres; el
        // resto son canales, playlists y anuncios que no se pueden reproducir.
        if id.len() != 11 || title.is_empty() || title == "NA" {
            continue;
        }
        if results.iter().any(|result| result.id == id) {
            continue;
        }
        results.push(SearchResult {
            id: id.to_string(),
            title: title.to_string(),
            channel,
            duration_secs: duration,
        });
    }
    results
}

/// Resuelve una playlist, álbum o enlace de YouTube Music en sus pistas.
fn yt_resolve(url: &str) -> Result<Vec<SearchResult>, String> {
    let args = vec![
        String::from("--no-warnings"),
        String::from("--flat-playlist"),
        String::from("--playlist-end"),
        String::from("100"),
        String::from("--print"),
        String::from("%(id)s|||%(title)s|||%(channel)s|||%(duration)s"),
        url.to_string(),
    ];
    let output = yt::run(&args).map_err(|err| crate::i18n::trf("no se pudo leer el enlace: {err}", &[crate::i18n::Arg::Named("err", &(err))]))?;
    Ok(parse_yt_lines(&String::from_utf8_lossy(&output.stdout)))
}

/// Devuelve la ruta del m4a en caché, descargándolo con yt-dlp si falta.
/// Descarga solo la miniatura de una pista ya cacheada (sin bloquear si falla).
fn yt_fetch_thumbnail(video_id: &str) {
    let dir = yt_cache_dir();
    let thumb = dir.join(format!("{video_id}.jpg"));
    if thumb.is_file() || !dir.is_dir() {
        return;
    }
    let args = vec![
        String::from("--no-warnings"),
        String::from("--skip-download"),
        String::from("--write-thumbnail"),
        String::from("--convert-thumbnails"),
        String::from("jpg"),
        String::from("-o"),
        dir.join("%(id)s.%(ext)s").to_string_lossy().into_owned(),
        format!("https://music.youtube.com/watch?v={video_id}"),
    ];
    yt::run_quiet(&args);
}

fn yt_fetch(video_id: &str) -> Result<PathBuf, String> {
    let path = yt_cache_path(video_id);
    if path.is_file() {
        yt_fetch_thumbnail(video_id);
        return Ok(path);
    }

    let dir = yt_cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| crate::i18n::trf("no se pudo crear {}: {e}", &[crate::i18n::Arg::Pos(&(dir.display())), crate::i18n::Arg::Named("e", &(e))]))?;

    let args = vec![
        String::from("--no-warnings"),
        String::from("--no-playlist"),
        String::from("-x"),
        String::from("--audio-format"),
        String::from("m4a"),
        String::from("--audio-quality"),
        String::from("5"),
        String::from("--embed-metadata"),
        String::from("--write-thumbnail"),
        String::from("--convert-thumbnails"),
        String::from("jpg"),
        String::from("-o"),
        dir.join("%(id)s.%(ext)s").to_string_lossy().into_owned(),
        format!("https://music.youtube.com/watch?v={video_id}"),
    ];
    yt::run(&args).map_err(|err| crate::i18n::trf("no se pudo descargar la pista: {err}", &[crate::i18n::Arg::Named("err", &(err))]))?;

    if path.is_file() {
        Ok(path)
    } else {
        Err(String::from(
            crate::i18n::tr("yt-dlp terminó pero no generó el archivo m4a esperado"),
        ))
    }
}

/// Descarga una pista y, si falla, espera 2 s y lo intenta una vez más. `yt::run`
/// ya reintenta tras actualizar yt-dlp cuando el error es de versión vieja;
/// esto cubre fallos pasajeros (un corte de red o un límite temporal).
fn yt_fetch_retry(video_id: &str, cancel: &AtomicBool) -> Result<PathBuf, String> {
    yt_fetch(video_id).or_else(|_| {
        if import_cancelled(cancel) {
            return Err(String::from(import_cancelled_message()));
        }
        std::thread::sleep(Duration::from_secs(2));
        if import_cancelled(cancel) {
            return Err(String::from(import_cancelled_message()));
        }
        yt_fetch(video_id)
    })
}

/// Identificador de una pista cacheada de YouTube (`<id>.m4a` en el caché).
fn yt_cached_id(path: &Path) -> Option<String> {
    if !path.starts_with(yt_cache_dir()) {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let looks_like_id = stem.len() == 11
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if looks_like_id {
        Some(stem)
    } else {
        None
    }
}

/// Pide a yt-dlp el título y el artista de una pista sin descargarla.
fn yt_metadata(video_id: &str) -> Option<(String, String)> {
    let args = vec![
        String::from("--no-warnings"),
        String::from("--skip-download"),
        String::from("--print"),
        String::from("%(track)s|||%(artist)s|||%(title)s|||%(uploader)s"),
        format!("https://music.youtube.com/watch?v={video_id}"),
    ];
    let output = yt::run(&args).ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().last()?.to_string();
    let parts: Vec<&str> = line.split("|||").collect();
    if parts.len() < 4 {
        return None;
    }
    let clean = |value: &str| {
        let value = value.trim();
        if value.is_empty() || value == "NA" {
            None
        } else {
            Some(value.to_string())
        }
    };
    let title = clean(parts[0]).or_else(|| clean(parts[2]))?;
    let artist = clean(parts[1])
        .or_else(|| clean(parts[3]))
        .unwrap_or_else(|| String::from("YouTube"));
    Some((title, artist))
}

// ---------------------------------------------------------------------------
// Discord Rich Presence
// ---------------------------------------------------------------------------
//
// Discord exige un Application ID propio (gratis, en el portal de
// desarrolladores). La actividad se construye en un hilo aparte para que la
// interfaz no se bloquee si Discord está cerrado.

#[derive(Clone)]
enum PresenceCmd {
    Playing {
        title: String,
        artist: String,
        album: String,
        elapsed_secs: f64,
        duration_secs: f64,
    },
    Paused {
        title: String,
        artist: String,
        album: String,
    },
    Clear,
}

/// Estado de la conexión con Discord, para mostrarlo en la interfaz.
#[derive(Clone, PartialEq, Eq)]
enum PresenceStatus {
    Disabled,
    Connecting,
    Connected,
    /// Discord rechazó la actividad o no se pudo conectar; lleva el motivo.
    Error(String),
}

/// Client ID de Discord, por orden: `DISCORD_CLIENT_ID`, el archivo
/// `music-player/discord_client_id` de la carpeta de configuración y, como
/// último recurso, el ID integrado al compilar con `APOLO_DISCORD_CLIENT_ID`.
/// Así una compilación oficial puede traer la actividad activada sin que el
/// usuario configure nada, pero el archivo siempre manda.
fn discord_client_id() -> Option<String> {
    if let Ok(id) = std::env::var("DISCORD_CLIENT_ID") {
        let id = id.trim().to_string();
        if !id.is_empty() {
            return Some(id);
        }
    }

    if let Some(base) = config_root() {
        if let Ok(text) = std::fs::read_to_string(base.join("music-player").join("discord_client_id")) {
            let id = text.trim().to_string();
            if !id.is_empty() {
                return Some(id);
            }
        }
    }

    let compiled = option_env!("APOLO_DISCORD_CLIENT_ID").unwrap_or("").trim();
    if compiled.is_empty() {
        None
    } else {
        Some(compiled.to_string())
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn presence_state(artist: &str, album: &str) -> String {
    if album.is_empty() || album == artist {
        artist.to_string()
    } else {
        crate::i18n::trf("{artist} — {album}", &[crate::i18n::Arg::Named("artist", &(artist)), crate::i18n::Arg::Named("album", &(album))])
    }
}

fn spawn_presence_worker(
    client_id: String,
    status: Sender<PresenceStatus>,
) -> Sender<PresenceCmd> {
    let (tx, rx) = std::sync::mpsc::channel::<PresenceCmd>();
    std::thread::spawn(move || {
        let mut client = discord::Client::new(&client_id);
        let mut last_cmd: Option<PresenceCmd> = None;
        let mut sent_at: Option<Instant> = None;
        let mut reported = PresenceStatus::Connecting;
        let _ = status.send(PresenceStatus::Connecting);

        loop {
            // Se despierta cada pocos segundos para reconectar si Discord se
            // cerró o se abrió después que la app, sin bloquear la interfaz.
            let incoming = match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(cmd) => Some(cmd),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            };
            let had_cmd = incoming.is_some();
            if let Some(cmd) = incoming {
                last_cmd = Some(cmd);
            }

            if !client.is_connected() {
                match client.connect() {
                    Ok(()) => {
                        sent_at = None;
                        if reported != PresenceStatus::Connected {
                            reported = PresenceStatus::Connected;
                            let _ = status.send(reported.clone());
                        }
                    }
                    Err(err) => {
                        let state = PresenceStatus::Error(err);
                        if reported != state {
                            reported = state.clone();
                            let _ = status.send(state);
                        }
                        continue;
                    }
                }
            }

            let Some(cmd) = last_cmd.clone() else {
                continue;
            };

            // La actividad se reenvía cada 20 s: Discord la descarta si el
            // cliente se reinició y así se recupera sola.
            let refresh = match sent_at {
                Some(at) => at.elapsed() >= Duration::from_secs(20),
                None => true,
            };
            if !had_cmd && !refresh {
                continue;
            }

            let result = match &cmd {
                PresenceCmd::Clear => client.clear(),
                PresenceCmd::Paused {
                    title,
                    artist,
                    album,
                } => client.set_activity(&discord::Activity {
                    details: title.clone(),
                    state: presence_state(artist, album),
                    start_ms: None,
                    end_ms: None,
                }),
                PresenceCmd::Playing {
                    title,
                    artist,
                    album,
                    elapsed_secs,
                    duration_secs,
                } => {
                    let start = now_ms() - (*elapsed_secs * 1000.0) as i64;
                    client.set_activity(&discord::Activity {
                        details: title.clone(),
                        state: presence_state(artist, album),
                        start_ms: Some(start),
                        end_ms: if *duration_secs > 0.5 {
                            Some(start + (*duration_secs * 1000.0) as i64)
                        } else {
                            None
                        },
                    })
                }
            };

            match result {
                Ok(()) => {
                    sent_at = Some(Instant::now());
                    if reported != PresenceStatus::Connected {
                        reported = PresenceStatus::Connected;
                        let _ = status.send(reported.clone());
                    }
                }
                Err(err) => {
                    // Se cierra la conexión y se reintenta en la próxima vuelta.
                    client.disconnect();
                    sent_at = None;
                    let state = PresenceStatus::Error(err);
                    if reported != state {
                        reported = state.clone();
                        let _ = status.send(state);
                    }
                }
            }
        }
    });

    tx
}

// ---------------------------------------------------------------------------
// Estado del reproductor
// ---------------------------------------------------------------------------

/// Fundido cruzado en curso: la pista anterior sigue sonando mientras se
/// apaga y la nueva entra subiendo el volumen.
struct FadeState {
    started: Instant,
    dur: f32,
    old: Sink,
}

#[derive(Default)]
struct PlayerState {
    library: Vec<LibraryEntry>,
    /// Índices de `library` que forman la cola de reproducción.
    queue: Vec<usize>,
    queue_position: usize,
    sink: Option<Sink>,
    /// Decodificación en curso: número de intento y canal con el resultado.
    play_rx: Option<(u64, Receiver<Option<(Vec<f32>, u32)>>)>,
    /// Intentos de reproducción, para descartar decodificaciones viejas.
    play_gen: u64,
    /// Pista que se está decodificando y si cuenta como escucha nueva.
    pending_play: Option<(PathBuf, bool)>,
    /// Hay que dejarla en pausa al terminar de decodificarla (un salto con el
    /// reproductor en pausa).
    pending_pause: bool,
    playing: bool,
    /// Segundo donde se dejó la pista guardada, para mostrarlo en pausa.
    resume_hint: Option<f64>,
    /// Segundo de la pista en el que empieza el audio del sink actual (tras
    /// un salto), porque `Sink::get_pos` vuelve a contar desde cero.
    seek_base: f64,
    /// Volumen de salida (0..1).
    volume: f32,
    output: Option<(OutputStream, OutputStreamHandle)>,
    cover: Option<egui::TextureHandle>,
    cover_for: Option<PathBuf>,
    /// Ajustes del ecualizador, compartidos con el audio en curso.
    eq: Arc<Mutex<EqSettings>>,
    /// Normalización de volumen (ReplayGain) compartida con el audio en curso.
    norm: Arc<Mutex<NormState>>,
    /// Fundido cruzado activo (si lo hay).
    fade: Option<FadeState>,
    /// Veces que se ha reproducido cada pista (ruta → veces).
    plays: std::collections::HashMap<String, u64>,
    /// Segundos escuchados por pista (ruta → segundos).
    listen_secs: std::collections::HashMap<String, u64>,
    /// Reproducciones recientes: (segundos unix, ruta), de vieja a nueva.
    history: Vec<(i64, PathBuf)>,
    /// Segundos de escucha pendientes de redondear al contador.
    pending_secs: f64,
    /// Atenuación del temporizador de apagado: 0 es volumen normal y 1 es
    /// silencio. Se aplica sobre `volume` mientras la música suena.
    sleep_fade: f32,
}

/// Segundos que dura el fundido de salida antes de que el temporizador detenga
/// la música.
const SLEEP_FADE_SECS: f32 = 8.0;

impl PlayerState {
    fn elapsed(&self) -> f64 {
        self.sink
            .as_ref()
            .map(|s| self.seek_base + s.get_pos().as_secs_f64())
            .or(self.resume_hint)
            .unwrap_or(0.0)
    }

    /// Volumen de salida que debe tener el sink ahora mismo.
    fn output_volume(&self) -> f32 {
        self.volume * (1.0 - self.sleep_fade)
    }

    /// Fija la atenuación del temporizador (0 = normal, 1 = silencio) y la
    /// aplica al sonido en curso. Durante un fundido cruzado la aplica
    /// `tick_fade` en el siguiente fotograma.
    fn set_sleep_fade(&mut self, fade: f32) {
        self.sleep_fade = fade.clamp(0.0, 1.0);
        if self.fade.is_none() {
            if let Some(sink) = self.sink.as_ref() {
                sink.set_volume(self.output_volume());
            }
        }
    }

    fn current(&self) -> Option<&LibraryEntry> {
        self.queue
            .get(self.queue_position)
            .and_then(|&i| self.library.get(i))
    }

    fn entry_at(&self, position: usize) -> Option<&LibraryEntry> {
        self.queue.get(position).and_then(|&i| self.library.get(i))
    }

    /// Corta el fundido cruzado y apaga la pista que se estaba desvaneciendo.
    fn cancel_fade(&mut self) {
        if let Some(fade) = self.fade.take() {
            fade.old.stop();
        }
    }

    /// Avanza el fundido cruzado (se llama en cada fotograma).
    fn tick_fade(&mut self) {
        let Some((done, _)) = self.fade.as_ref().map(|fade| {
            let t = (fade.started.elapsed().as_secs_f32() / fade.dur).clamp(0.0, 1.0);
            if let Some(sink) = self.sink.as_ref() {
                sink.set_volume(self.output_volume() * t);
            }
            fade.old.set_volume(self.output_volume() * (1.0 - t));
            (t >= 1.0, t)
        }) else {
            return;
        };
        if done {
            self.cancel_fade();
            if let Some(sink) = self.sink.as_ref() {
                sink.set_volume(self.output_volume());
            }
        }
    }

    /// Arranca `position` mezclándola con la pista actual durante `secs`.
    fn start_crossfade(&mut self, position: usize, secs: f32) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        let Some(handle) = self.output.as_ref().map(|(_, h)| h.clone()) else {
            return false;
        };
        let position = position.min(self.queue.len() - 1);
        let Some(entry) = self.entry_at(position).cloned() else {
            return false;
        };
        self.apply_track_gain(&entry.path);
        let Some(source) = SymphoniaSource::open(&entry.path, 0.0) else {
            return false;
        };
        let sample_rate = source.sample_rate;
        let Ok(sink) = Sink::try_new(&handle) else {
            return false;
        };
        sink.append(EqSource::new(
            source,
            sample_rate,
            self.eq.clone(),
            self.norm.clone(),
        ));
        sink.set_volume(0.0);
        sink.play();

        self.seek_base = 0.0;
        self.cancel_fade();
        let Some(old) = self.sink.replace(sink) else {
            self.sink = None;
            return false;
        };

        self.queue_position = position;
        self.playing = true;
        self.cover = None;
        self.cover_for = None;
        self.fade = Some(FadeState {
            started: Instant::now(),
            dur: secs.clamp(0.3, 20.0),
            old,
        });
        true
    }

    fn duration(&self) -> f64 {
        self.current().map(|e| e.duration_secs).unwrap_or(0.0)
    }

    /// Añade los archivos de `path` a la biblioteca (y a la cola si estaba vacía).
    fn add_path(&mut self, path: &Path) {
        let mut files = Vec::new();
        if path.is_dir() {
            discover_tracks(path, &mut files);
        } else if path.is_file() {
            files.push(path.to_path_buf());
        }

        for file in files {
            if self.library.iter().any(|e| e.path == file) {
                continue;
            }
            if let Some(entry) = metadata_from_path(&file) {
                self.library.push(entry);
            }
        }

        if self.queue.is_empty() && !self.library.is_empty() {
            self.queue = (0..self.library.len()).collect();
        }
    }

    /// Pone la pista `library_idx` justo detrás de la que suena. Si ya estaba
    /// en la cola, la mueve; la pista actual no cambia. Devuelve `false` si
    /// esa pista es la que ya suena o si la cola está vacía.
    fn queue_play_next(&mut self, library_idx: usize) -> bool {
        let current = self.queue_position;
        if self.queue.is_empty() || current >= self.queue.len() {
            return false;
        }
        if self.queue.get(current) == Some(&library_idx) {
            return false;
        }
        let position = match self.queue.iter().position(|&i| i == library_idx) {
            Some(position) => position,
            None => {
                self.queue.push(library_idx);
                self.queue.len() - 1
            }
        };
        let item = self.queue.remove(position);
        if position < current {
            self.queue_position -= 1;
        }
        let target = (self.queue_position + 1).min(self.queue.len());
        self.queue.insert(target, item);
        true
    }

    /// Añade `library_idx` al final de la cola si no está ya. Devuelve `false`
    /// si ya estaba.
    fn queue_add_last(&mut self, library_idx: usize) -> bool {
        if self.queue.contains(&library_idx) {
            return false;
        }
        self.queue.push(library_idx);
        if self.queue.len() == 1 || self.queue_position >= self.queue.len() {
            self.queue_position = 0;
        }
        true
    }

    /// Mueve la pista `position` de la cola justo detrás de la que suena.
    /// Devuelve `false` si ya está detrás o si es la que suena.
    fn queue_pin_next(&mut self, position: usize) -> bool {
        let current = self.queue_position;
        let len = self.queue.len();
        if position >= len || current >= len || position == current || position == current + 1 {
            return false;
        }
        let item = self.queue.remove(position);
        if position < current {
            self.queue_position -= 1;
        }
        let target = (self.queue_position + 1).min(self.queue.len());
        self.queue.insert(target, item);
        true
    }

    /// Índice de la pista siguiente (la cola es circular).
    fn next_index(&self) -> Option<usize> {
        if self.queue.is_empty() {
            None
        } else {
            Some((self.queue_position + 1) % self.queue.len())
        }
    }

    /// Índice de la pista anterior (la cola es circular).
    fn prev_index(&self) -> Option<usize> {
        if self.queue.is_empty() {
            None
        } else if self.queue_position == 0 {
            Some(self.queue.len() - 1)
        } else {
            Some(self.queue_position - 1)
        }
    }

    /// Carga y reproduce la pista `position` de la cola desde `seek_secs`.
    /// Devuelve `false` si no se pudo iniciar.
    fn start_track(&mut self, position: usize, seek_secs: f64) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        self.queue_position = position.min(self.queue.len() - 1);
        self.resume_hint = None;
        self.seek_base = seek_secs.max(0.0);

        let Some(entry) = self.current().cloned() else {
            return false;
        };
        let Some(handle) = self.output.as_ref().map(|(_, h)| h.clone()) else {
            self.playing = false;
            return false;
        };

        self.cancel_fade();
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }

        // Decodificación en streaming: el audio arranca en cuanto llega el
        // primer paquete, sin esperar a decodificar la canción entera.
        self.apply_track_gain(&entry.path);
        let Some(source) = SymphoniaSource::open(&entry.path, seek_secs) else {
            self.playing = false;
            return false;
        };
        let sample_rate = source.sample_rate;
        let Ok(sink) = Sink::try_new(&handle) else {
            self.playing = false;
            return false;
        };
        sink.append(EqSource::new(
            source,
            sample_rate,
            self.eq.clone(),
            self.norm.clone(),
        ));
        sink.set_volume(self.output_volume());
        sink.play();
        self.playing = true;
        self.sink = Some(sink);
        self.play_gen += 1;
        self.play_rx = None;
        self.pending_play = None;
        self.pending_pause = false;
        // Los saltos de tiempo no cuentan como escucha nueva.
        if seek_secs <= 0.5 {
            self.record_play(&entry.path);
        }
        self.cover = None;
        self.cover_for = None;
        true
    }

    /// El audio se decodifica en streaming al iniciar la pista, así que ya no
    /// hay decodificación en segundo plano que recoger.
    fn poll_decode(&mut self) {}

    /// Suma una escucha a la pista, la apunta al historial y guarda.
    fn record_play(&mut self, path: &Path) {
        let key = path.to_string_lossy().into_owned();
        *self.plays.entry(key).or_insert(0) += 1;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs() as i64)
            .unwrap_or(0);
        match self.history.last_mut() {
            // Repetir la misma pista no llena el historial; solo actualiza la hora.
            Some((stamp, last)) if last == path => *stamp = now,
            _ => {
                self.history.push((now, path.to_path_buf()));
                if self.history.len() > 500 {
                    let excess = self.history.len() - 500;
                    self.history.drain(0..excess);
                }
            }
        }
        self.save_stats();
    }

    /// Suma tiempo de escucha a la pista actual, redondeando al segundo.
    fn add_listen(&mut self, secs: f64) {
        if !self.playing || secs <= 0.0 {
            return;
        }
        let Some(entry) = self.current() else {
            return;
        };
        let key = entry.path.to_string_lossy().into_owned();
        self.pending_secs += secs;
        if self.pending_secs >= 1.0 {
            let whole = self.pending_secs.floor();
            *self.listen_secs.entry(key).or_insert(0) += whole as u64;
            self.pending_secs -= whole;
        }
    }

    /// Guarda contadores, segundos e historial de una vez.
    fn save_stats(&self) {
        save_plays(&PlayStats {
            counts: self.plays.clone(),
            seconds: self.listen_secs.clone(),
        });
        save_history(&self.history);
    }

        /// Cambia el volumen (0..1) y lo aplica al sonido en curso.
    fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(sink) = &self.sink {
            sink.set_volume(self.output_volume());
        }
    }

    /// Calcula la ganancia que pide la pista y la deja lista para el filtro.
    fn apply_track_gain(&self, path: &Path) {
        let mut norm = self.norm.lock().unwrap_or_else(|error| error.into_inner());
        norm.gain = if norm.enabled {
            replay_gain_db(path)
                .map(|db| db_to_gain(db).clamp(0.05, 4.0))
                .unwrap_or(1.0)
        } else {
            1.0
        };
    }

    /// Recalcula la ganancia de la pista actual (al activar o quitar la
    /// normalización desde la ventana de audio).
    pub(crate) fn refresh_gain(&self) {
        if let Some(entry) = self.current() {
            let path = entry.path.clone();
            self.apply_track_gain(&path);
        }
    }


    fn toggle_play(&mut self) {
        if self.sink.is_some() {
            if self.playing {
                if let Some(sink) = self.sink.as_ref() {
                    sink.pause();
                }
                self.cancel_fade();
                self.playing = false;
                self.save_stats();
            } else {
                if let Some(sink) = self.sink.as_ref() {
                    sink.play();
                }
                self.playing = true;
            }
        } else if self.play_rx.is_some() {
            // Ya se está cargando la pista: no hace falta pedirla otra vez.
        } else if !self.queue.is_empty() {
            let resume = self.resume_hint.take().unwrap_or(0.0);
            self.start_track(self.queue_position, resume);
        }
    }

    fn next_track(&mut self) -> bool {
        match self.next_index() {
            Some(next) => self.start_track(next, 0.0),
            None => false,
        }
    }

    fn prev_track(&mut self) -> bool {
        match self.prev_index() {
            Some(prev) => self.start_track(prev, 0.0),
            None => false,
        }
    }

    fn stop(&mut self) {
        self.cancel_fade();
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
        self.sleep_fade = 0.0;
        self.playing = false;
        self.resume_hint = None;
        self.seek_base = 0.0;
        // Si había una canción decodificándose, que no suene al llegar.
        self.play_gen += 1;
        self.play_rx = None;
        self.pending_play = None;
        self.pending_pause = false;
    }

    /// Reanuda la pista actual desde `secs`, conservando el estado pausa/play.
    fn seek(&mut self, secs: f64) {
        let was_playing = self.playing;
        let position = self.queue_position;
        // Evita pedir un instante igual o posterior al final de la pista, que
        // no tiene audio que decodificar y detendría la reproducción.
        let target = secs.max(0.0).min((self.duration() - 0.05).max(0.0));
        if !self.start_track(position, target) {
            return;
        }
        if !was_playing {
            // La pista aún se está decodificando: se queda en pausa al llegar.
            self.pending_pause = true;
            if let Some(sink) = self.sink.as_ref() {
                sink.pause();
            }
            self.playing = false;
        }
    }

    /// Salta a la pista siguiente si la actual ya terminó.
    /// Devuelve `true` si efectivamente avanzó.
    fn advance_if_finished(&mut self) -> bool {
        let finished = self
            .sink
            .as_ref()
            .map(|s| s.empty())
            .unwrap_or(false);
        if self.playing && finished {
            self.next_track()
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Aplicación
// ---------------------------------------------------------------------------

/// Acciones que la interfaz pide ejecutar tras dibujarse.
// En Windows MPRIS no construye algunas variantes, pero se mantienen para
// compartir el mismo código de la interfaz.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone)]
enum Action {
    ScanDefault,
    AddFolder(String),
    /// Vigilar una carpeta: se escanea sola al arrancar y cada 30 s.
    WatchFolder(String),
    /// Activar o desactivar que las vigiladas incluyan subcarpetas.
    SetWatchSubfolders(bool),
    /// Quitar una carpeta de las vigiladas.
    UnwatchFolder(usize),
    Select(usize),
    PlayPause,
    Next,
    Prev,
    Stop,
    Seek(f64),
    ClearQueue,
    ToggleTheme,
    SetThemeKind(ThemeKind),
    SetAccent(usize),
    SetDensity(Density),
    /// Escala de toda la interfaz (0.9 – 1.5).
    SetScale(f32),
    /// Activar o desactivar las animaciones.
    SetReduceMotion(bool),
    /// Idioma de la interfaz.
    SetLang(Lang),
    SearchYt,
    PlayYt(usize),
    ImportYt,
    /// Detiene la importación en curso; las pistas ya descargadas se conservan.
    CancelImport,
    /// Busca en iTunes la carátula de esa pista (editor de etiquetas).
    FetchCover(usize),
    /// Busca en iTunes carátulas para las pistas que no tienen.
    FetchMissingCovers,
    /// Exporta una copia de seguridad (zip) a esa ruta.
    ExportBackup(String),
    /// Pide confirmación y luego importa una copia de seguridad.
    ImportBackup(String),
    /// Importa la copia ya confirmada.
    ConfirmImportBackup(String),
    UpdateYtdlp,
    ToggleShuffle,
    SetShuffle(bool),
    SetLoop(LoopMode),
    CycleLoop,
    Quit,
    PlayLibrary(usize),
    AddToPlaylist(usize),
    CreatePlaylist,
    PlayPlaylist(usize),
    DeletePlaylist(usize),
    PlayPlaylistTrack(usize, usize),
    /// Quita una pista de la biblioteca (el archivo queda en el disco).
    RemoveFromLibrary(usize),
    /// Quita una pista concreta de una playlist.
    RemovePlaylistTrack(usize, usize),
    /// Quita de la biblioteca todas las pistas de un álbum.
    RemoveAlbum(String),
    /// Fondo del panel central: `None` vuelve al color del tema.
    SetBackground(Option<String>),
    SetBackgroundOpacity(f32),
    /// Tomar (o no) los colores de la foto como tema de la aplicación.
    SetImageTheme(bool),
    /// Guarda la apariencia actual como un tema con ese nombre.
    SaveTheme(String),
    /// Borra el tema guardado en esa posición.
    DeleteTheme(usize),
    /// Aplica el tema guardado en esa posición.
    ApplyTheme(usize),
    /// Importa una imagen y la guarda (y aplica) como tema.
    ImportTheme { name: String, path: String },
    SetView(View),
    /// Abre o cierra la vista «Ahora suena».
    ToggleNowPlaying,
    /// Muestra u oculta la cola lateral de «Ahora suena».
    ToggleNowQueue,
    OpenPlaylist(usize),
    SetVolume(f32),
    RepairYtTitles,
    QueueMoveUp(usize),
    QueueMoveDown(usize),
    QueueRemove(usize),
    /// Reproducir a continuación: pone la pista justo detrás de la que suena.
    PlayNext(usize),
    /// Añade la pista al final de la cola.
    AddToQueue(usize),
    /// Fija como siguiente una pista que ya está en la cola.
    QueuePlayNext(usize),
    PlayCollection(Vec<usize>),
    /// Guarda la cola como lista M3U en esa ruta (vacía = carpeta de datos).
    ExportM3u(String),
    /// Añade a la cola las pistas de una lista M3U.
    ImportM3u(String),
    /// Detiene la música dentro de N minutos (`None` desactiva).
    SetSleepTimer(Option<u32>),
    QueueDragStart(usize),
    QueueDragEnd(usize),
    ToggleSelect(usize),
    SelectRange(Vec<usize>),
    ToggleFavorite(usize),
    SetSortMode(u8),
    ViewLyrics(usize),
    OpenTagEditor(usize),
    SaveTagEditor,
    /// Reproduce una pista que no se ha escuchado (o la menos escuchada).
    Surprise,
    /// Genera y reproduce el Mix del día.
    DailyMix,
    CloseTagEditor,
    ClearSelection,
    PlaySelected,
    AddSelectedToPlaylist,
    RemoveSelected,
}

/// Mensajes del hilo que arregla los nombres de las pistas de YouTube.
enum RepairMsg {
    Track {
        path: PathBuf,
        id: String,
        title: String,
        artist: String,
    },
    Finished {
        failed: usize,
    },
}

/// Mensajes del hilo que busca carátulas en iTunes.
enum CoverMsg {
    /// Pistas revisadas y total.
    Progress(usize, usize),
    /// Carátula encontrada para la pista `index` de la biblioteca.
    Found { index: usize, bytes: Vec<u8> },
    /// Fin: cuántas se encontraron y cuántas quedaron sin resultado.
    Finished { found: usize, missing: usize },
}

/// Borrado pendiente de confirmación desde la interfaz.
#[derive(Clone)]
struct Confirm {
    title: String,
    body: String,
    action: Action,
}

/// Sección que se muestra en el panel central.
#[derive(Clone, PartialEq, Eq)]
enum View {
    Library,
    Favorites,
    Albums,
    Artists,
    Album(String),
    Artist(String),
    Queue,
    YouTube,
    Playlist(usize),
    Home,
    History,
}

/// Gestor de las teclas multimedia del teclado.
type MediaKeyManager = GlobalHotKeyManager;

pub struct App {
    theme: CustomTheme,
    st: PlayerState,
    /// Ruta escrita por el usuario para añadir una carpeta concreta.
    path_input: String,
    /// Ruta escrita para vigilar una carpeta nueva.
    watch_input: String,
    /// Próximo escaneo automático de las carpetas vigiladas.
    watch_scan_at: Option<Instant>,
    /// `false` si no se pudo abrir ningún dispositivo de audio.
    audio_ok: bool,
    /// Contexto de egui para despertar la interfaz desde los hilos de trabajo.
    ctx: egui::Context,
    /// `false` si `yt-dlp` no está disponible.
    yt_ok: bool,
    /// Versión detectada, para mostrarla en la sección de YouTube.
    yt_version: Option<String>,
    /// `true` si se usa la copia gestionada en la caché (actualizable sin sudo).
    yt_managed: bool,
    /// Hay una descarga/actualización de yt-dlp en curso.
    yt_updating: bool,
    yt_update_rx: Option<Receiver<Result<yt::Update, String>>>,
    search_input: String,
    search_results: Vec<SearchResult>,
    search_rx: Option<Receiver<Result<Vec<SearchResult>, String>>>,
    /// Descarga en curso, si hay alguna.
    downloading: Option<SearchResult>,
    /// Descargas pedidas que esperan su turno (se hacen una tras otra).
    download_queue: std::collections::VecDeque<SearchResult>,
    download_rx: Option<Receiver<Result<(SearchResult, PathBuf), String>>>,
    /// Enlace de playlist/álbum a importar.
    import_input: String,
    import_rx: Option<Receiver<ImportMsg>>,
    import_total: usize,
    import_done: usize,
    /// Pistas de la importación en curso que no se pudieron descargar.
    import_errors: usize,
    /// Resultados ya descargados que esperan a que terminen las pistas
    /// anteriores para añadirse a la cola en el orden de la lista.
    import_order: ImportOrder,
    /// Se pone en `true` para cancelar la importación en curso.
    import_cancel: Arc<AtomicBool>,
    /// Último aviso o error (búsqueda, descarga, reproducción).
    status: Option<String>,
    /// Canal al hilo que habla con Discord (None si no hay client id).
    presence: Option<Sender<PresenceCmd>>,
    presence_status: PresenceStatus,
    presence_status_rx: Option<Receiver<PresenceStatus>>,
    /// Pista y estado ya enviados a Discord, para no repetir mensajes.
    presence_key: Option<(PathBuf, bool)>,
    loop_mode: LoopMode,
    shuffle: bool,
    shuffle_seed: u64,
    playlists: Vec<Playlist>,
    selected_playlist: Option<usize>,
    new_playlist_name: String,
    /// Sección visible en el panel central.
    view: View,
    /// Vista «Ahora suena»: portada grande y fondo del color de la portada.
    now_playing: bool,
    /// La ventana está en pantalla completa (F11).
    fullscreen: bool,
    /// Icono y menú de la bandeja del sistema (`None` si no hay bandeja).
    tray: Option<tray::Tray>,
    /// Último estado de reproducción enviado a la etiqueta de la bandeja.
    tray_playing: Option<bool>,
    /// Colores de la portada actual para «Ahora suena»: (ruta, arriba, abajo, acento).
    np_cover: Option<(PathBuf, Color32, Color32, Color32)>,
    /// Pistas marcadas como favoritas (rutas).
    favorites: std::collections::HashSet<PathBuf>,
    /// Criterio de ordenación de la biblioteca (0 título, 1 artista, 2 álbum, 3 duración).
    sort_mode: u8,
    /// Ventana de letras abierta.
    lyrics_window: bool,
    /// Letras de la pista abierta (con tiempos si el archivo los trae).
    lyrics: lyrics::Lyrics,
    /// Aviso de la ventana de letras: buscando, sin resultados, etc.
    lyrics_status: Option<String>,
    /// Búsqueda de letras en LRCLIB en curso.
    lyrics_rx: Option<Receiver<Result<lyrics::Lyrics, String>>>,
    /// Pista cuyas letras se están mostrando.
    lyrics_for: Option<PathBuf>,
    /// Última línea a la que se desplazó la ventana, para no repetirlo.
    lyrics_scrolled: Option<usize>,
    /// Ventana del editor de etiquetas abierta.
    tag_editor: Option<usize>,
    /// Campos del editor de etiquetas.
    tag_title: String,
    tag_artist: String,
    tag_album: String,
    /// Ruta escrita para la nueva carátula.
    tag_cover_input: String,
    /// Bytes de la carátula a incrustar (si se cargó).
    tag_cover_bytes: Option<Vec<u8>>,
    /// Texto del buscador superior.
    filter: String,
    /// Miniaturas ya decodificadas (`None` si la portada no se pudo leer).
    thumbs: std::collections::HashMap<PathBuf, Option<egui::TextureHandle>>,
    /// Caché de filas de la biblioteca para no reordenar ni clonar cada fotograma.
    library_rows_cache: Option<((usize, String, u8, usize), Vec<crate::ui::TrackRow>)>,
    /// Canal para recibir miniaturas decodificadas en segundo plano.
    thumb_rx: Option<std::sync::mpsc::Receiver<(PathBuf, Option<(usize, usize, Vec<u8>)>)>>,
    /// Indica si un hilo está decodificando miniaturas.
    thumb_decoding: bool,
    /// Canal del hilo que escanea las carpetas de música (tarda con muchas
    /// pistas y bloqueaba la interfaz).
    scan_rx: Option<Receiver<Vec<LibraryEntry>>>,
    /// El escaneo en curso es de las carpetas vigiladas.
    scan_watched: bool,
    /// Búsqueda de carátulas en iTunes en curso.
    cover_rx: Option<Receiver<CoverMsg>>,
    /// Progreso de la búsqueda de carátulas: (hechas, total).
    cover_progress: Option<(usize, usize)>,
    /// Canal del hilo que repara títulos de YouTube (mientras trabaja).
    repair_rx: Option<Receiver<RepairMsg>>,
    repair_done: usize,
    repair_total: usize,
    /// Ajustes del ecualizador (compartidos con el audio en curso).
    eq: Arc<Mutex<EqSettings>>,
    /// Normalización de volumen (compartida con el audio en curso).
    norm: Arc<Mutex<NormState>>,
    /// Ventana de ecualizador y fundido abierta.
    eq_window: bool,
    /// Preajustes del ecualizador guardados por el usuario.
    eq_presets: Vec<EqPreset>,
    /// Nombre escrito para guardar un preajuste.
    eq_preset_input: String,
    /// Ruta escrita para exportar o importar una copia de seguridad.
    backup_input: String,
    /// Último aviso escrito en `errores.log`, para no repetirlo.
    logged_status: Option<String>,
    /// Segundos de fundido cruzado (0 = desactivado).
    crossfade_secs: f32,
    /// Gestor de teclas multimedia (se conserva vivo mientras la app funciona).
    _hotkeys: Option<MediaKeyManager>,
    /// Acciones pedidas por las teclas multimedia, pendientes de aplicar.
    hotkey_actions: Arc<Mutex<Vec<Action>>>,
    /// Pide el foco del buscador en el siguiente fotograma (Ctrl+F).
    focus_search: bool,
    /// Apariencia elegida (tema, acento, densidad y ventana).
    settings: Settings,
    /// Ventana de apariencia abierta.
    appearance_window: bool,
    /// Ventana de atajos de teclado abierta.
    shortcuts_window: bool,
    /// Panel de personalización del tablero de Inicio abierto.
    home_customize: bool,
    /// Cuándo apareció Inicio, para animar la entrada de las tarjetas.
    home_anim_at: Option<Instant>,
    /// Texto del widget de búsqueda rápida de Inicio.
    home_search: String,
    /// Tarjeta recién movida, para el destello al reordenar.
    home_flash: Option<(HomeWidget, Instant)>,
    /// Última vez que se guardaron las escuchas mientras sonaba algo.
    stats_saved_at: Option<Instant>,
    /// Pistas sugeridas por "Sorpresa" con su timestamp (segundos unix).
    surprise_seen: std::collections::HashMap<String, i64>,
    /// Pista que "Sorpresa" puso en reproducción y el `play_gen` con que arrancó,
    /// para saber si un salto pertenece a esa misma reproducción.
    surprise_active: Option<(PathBuf, u64)>,
    /// Borrado a la espera de que el usuario confirme.
    confirm: Option<Confirm>,
    /// Ruta escrita en Ajustes para usar como fondo.
    bg_input: String,
    /// Foto de fondo ya decodificada y la ruta de la que salió.
    bg_texture: Option<egui::TextureHandle>,
    /// Copia difuminada de la foto, para rellenar los laterales del panel.
    bg_blur: Option<egui::TextureHandle>,
    /// Fondo animado de un GIF, ya decodificado.
    bg_gif: Option<ui::GifBackground>,
    /// Fondo de vídeo corto, decodificado por ffmpeg en segundo plano.
    bg_video: Option<ui::VideoBackground>,
    bg_loaded: Option<String>,
    /// Colores sacados de la foto para el tema (si está activado).
    image_palette: Option<ImagePalette>,
    /// Logo de la aplicación ya cargado como textura.
    logo: Option<egui::TextureHandle>,
    /// Temas guardados por el usuario.
    saved_themes: Vec<SavedTheme>,
    /// Nombre escrito para guardar/importar un tema.
    theme_name_input: String,
    /// Ruta escrita para importar un tema desde una imagen.
    theme_import_input: String,
    /// Última vez que se guardó la geometría de la ventana.
    window_save_at: Option<Instant>,
    /// Firma de la cola ya guardada, para no escribir el archivo en cada frame.
    queue_sig: u64,
    /// Segundo ya escrito en la firma de la cola (evita escribir cada frame).
    queue_secs: i64,
    /// Última vez que se guardó la cola con la reproducción en marcha.
    queue_saved_at: Option<Instant>,
    /// Anuncio MPRIS en el bus de sesión (None si no se pudo arrancar).
    mpris: Option<mpris::Mpris>,
    /// Pista y estado ya publicados en MPRIS, para no repetir señales.
    mpris_key: Option<(String, bool, bool, u8, i32)>,
    /// Última vez que se actualizó la posición en MPRIS.
    mpris_at: Option<Instant>,
    /// Instante en el que el temporizador detiene la música.
    sleep_at: Option<Instant>,
    /// Ventana del temporizador abierta.
    sleep_window: bool,
    /// Ruta de la lista M3U que se exporta o se añade a la cola.
    m3u_input: String,
    /// Pistas de la biblioteca marcadas con Ctrl o Mayús.
    selection: Vec<usize>,
    /// Última pista marcada, para seleccionar rangos con Mayús.
    selection_anchor: Option<usize>,
    /// Fila de la cola que se está arrastrando.
    queue_drag: Option<usize>,
}

/// Modo de repetición al terminar una pista.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LoopMode {
    Off,
    All,
    One,
}

impl LoopMode {
    fn next(self) -> Self {
        match self {
            LoopMode::Off => LoopMode::All,
            LoopMode::All => LoopMode::One,
            LoopMode::One => LoopMode::Off,
        }
    }

    fn label(self) -> &'static str {
        match self {
            LoopMode::Off => "off",
            LoopMode::All => crate::i18n::tr("todas"),
            LoopMode::One => crate::i18n::tr("una"),
        }
    }

    /// Código corto para comparar estados sin depender del orden del enum.
    fn code(self) -> u8 {
        match self {
            LoopMode::Off => 0,
            LoopMode::All => 1,
            LoopMode::One => 2,
        }
    }
}

/// Carpetas y familias de fuentes del sistema que se usan como respaldo.
#[cfg(unix)]
fn system_font_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for family in [
        "Noto Sans CJK JP",
        "Noto Sans CJK SC",
        "Noto Sans",
        "Noto Sans Symbols 2",
        "Noto Sans Arabic",
        "Noto Sans Devanagari",
        "Noto Sans Thai",
        "DejaVu Sans",
        "FreeSans",
        "Symbola",
    ] {
        let Ok(output) = std::process::Command::new("fc-match")
            .args(["-f", "%{file}", family])
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let file = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !file.is_empty() {
            paths.push(PathBuf::from(file));
        }
    }
    // Rutas habituales por si fontconfig no está (o no conoce la familia).
    for fallback in [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
    ] {
        paths.push(PathBuf::from(fallback));
    }
    paths
}

#[cfg(windows)]
fn system_font_paths() -> Vec<PathBuf> {
    let dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
        .join("Fonts");
    [
        "segoeui.ttf",
        "seguisym.ttf",
        "arial.ttf",
        "tahoma.ttf",
        "misaki.ttf",
        "malgun.ttf",
        "msyh.ttc",
        "meiryo.ttc",
        "Nirmala.ttf",
    ]
    .iter()
    .map(|name| dir.join(name))
    .collect()
}


/// Añade fuentes del sistema como último recurso para que los títulos con
/// alfabetos no latinos (chino, japonés, coreano, árabe, símbolos…) no
/// aparezcan como cuadrados en la interfaz.
fn install_fallback_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // Se deduplica por (ruta, índice) para poder cargar varias caras de una
    // misma colección .ttc (CJK suele traer JP/KR/SC/TC en índices 0..3).
    let mut seen: std::collections::HashSet<(PathBuf, u32)> =
        std::collections::HashSet::new();
    let mut position = 0;
    for path in system_font_paths() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        // Solo sfnt válidos (ttf, otf o colección ttc): egui aborta si el
        // archivo no se puede interpretar como fuente.
        let ok = matches!(
            bytes.get(..4),
            Some([0x00, 0x01, 0x00, 0x00]) | Some(b"OTTO") | Some(b"ttcf") | Some(b"true")
        );
        if !ok {
            continue;
        }
        // De las colecciones .ttc se carga la primera cara.
        let indices: Vec<u32> = vec![0];
        for index in indices {
            if !seen.insert((path.clone(), index)) {
                continue;
            }
            let key = format!("sistema-{position}");
            position += 1;
            let data = egui::FontData {
                font: std::borrow::Cow::Owned(bytes.clone()),
                index,
                tweak: egui::FontTweak::default(),
            };
            fonts.font_data.insert(key.clone(), std::sync::Arc::new(data));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(key.clone());
            }
        }
    }
    ctx.set_fonts(fonts);
}

impl App {
    /// Abre la ventana de letras de `entry` y, si no hay ninguna, las busca en
    /// LRCLIB sin bloquear la interfaz.
    fn open_lyrics(&mut self, entry: &LibraryEntry) {
        self.lyrics_window = true;
        self.load_lyrics(entry);
    }

    /// Carga las letras de la pista actual para la vista «Ahora suena»: solo
    /// las pide si no son ya las de esta pista.
    fn ensure_np_lyrics(&mut self) {
        let Some(entry) = self.st.current().cloned() else {
            return;
        };
        let same = self.lyrics_for.as_ref() == Some(&entry.path);
        if same
            && (self.lyrics.has_text()
                || self.lyrics_rx.is_some()
                || self.lyrics_status.is_some())
        {
            return;
        }
        self.load_lyrics(&entry);
    }

    /// Busca las letras de `entry` (archivo, copia, etiquetas o LRCLIB).
    fn load_lyrics(&mut self, entry: &LibraryEntry) {
        self.lyrics_scrolled = None;
        self.lyrics_rx = None;
        self.lyrics_status = None;
        self.lyrics_for = Some(entry.path.clone());
        self.lyrics = lyrics::Lyrics::default();

        // 1) Archivo junto a la pista, 2) copia descargada, 3) etiquetas.
        if let Some(found) =
            lyrics::load_sidecar(&entry.path).or_else(|| lyrics::load_cached(&entry.path))
        {
            self.lyrics = found;
        } else if let Some(found) = embedded_lyrics(entry) {
            self.lyrics = found;
        }
        if self.lyrics.has_text() {
            return;
        }

        self.lyrics_status = Some(String::from(crate::i18n::tr("Buscando letra en LRCLIB…")));
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        let title = entry.title.clone();
        let artist = entry.artist.clone();
        let album = entry.album.clone();
        let duration = entry.duration_secs;
        let path = entry.path.clone();
        std::thread::spawn(move || {
            let result = lyrics::fetch(&title, &artist, &album, duration).map(|text| {
                lyrics::save_cached(&path, &text);
                lyrics::parse(&text)
            });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.lyrics_rx = Some(rx);
    }

    /// Recoge el resultado de la búsqueda de letras en curso.
    fn poll_lyrics(&mut self) {
        let Some(rx) = self.lyrics_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(found)) => {
                self.lyrics = found;
                self.lyrics_status = None;
                self.lyrics_scrolled = None;
                self.lyrics_rx = None;
                logfile::write(crate::i18n::tr("Letras: encontradas en LRCLIB."));
            }
            Ok(Err(err)) => {
                logfile::write(&crate::i18n::trf("Letras: {err}", &[crate::i18n::Arg::Named("err", &(err))]));
                self.lyrics_status = Some(err);
                self.lyrics_rx = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.lyrics_status = Some(String::from(crate::i18n::tr("No se pudo buscar la letra.")));
                self.lyrics_rx = None;
            }
        }
    }

    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fallback_fonts(&cc.egui_ctx);
        // En las builds de depuración egui marca en naranja los widgets que no
        // caen en píxeles enteros: es ruido, y en el móvil ensucia la pantalla.
        #[cfg(debug_assertions)]
        cc.egui_ctx
            .style_mut(|style| style.debug.show_unaligned = false);
        let mut st = PlayerState::default();
        st.volume = 1.0;
        let stats = load_plays();
        st.plays = stats.counts;
        st.listen_secs = stats.seconds;
        st.history = load_history();
        if let Ok(output) = OutputStream::try_default() {
            st.output = Some(output);
        }
        let audio_ok = st.output.is_some();

        // Las pistas y el yt-dlp gestionado vivían en la caché: se pasan a los
        // datos antes de mirar qué yt-dlp hay.
        migrate_yt_cache();
        yt::migrate();

        // Biblioteca guardada de sesiones anteriores.
        for line in read_lines(&library_file()) {
            let path = remap_yt_path(PathBuf::from(&line));
            if path.is_file() && !st.library.iter().any(|entry| entry.path == path) {
                if let Some(entry) = metadata_from_path(&path) {
                    st.library.push(entry);
                }
            }
        }
        let saved = load_queue();
        let mut restored = Vec::new();
        for path in &saved.paths {
            if let Some(index) = st.library.iter().position(|entry| entry.path == *path) {
                if !restored.contains(&index) {
                    restored.push(index);
                }
            }
        }
        if !restored.is_empty() {
            st.queue_position = saved.position.min(restored.len() - 1);
            st.queue = restored;
            // Retoma donde se dejó, pero en pausa: sin audio sorpresa al abrir.
            let resume = if let Some(entry) = st.entry_at(st.queue_position) {
                if saved.secs > 0.5 && saved.secs + 0.25 < entry.duration_secs {
                    Some(saved.secs)
                } else {
                    None
                }
            } else {
                None
            };
            st.resume_hint = resume;
        } else if !st.library.is_empty() {
            st.queue = (0..st.library.len()).collect();
        }

        let settings = load_settings();
        let english = match settings.lang {
            Some(lang) => lang == Lang::En,
            None => crate::i18n::system_english(),
        };
        crate::i18n::set_english(english);
        cc.egui_ctx.set_zoom_factor(settings.scale);
        let image_palette = if settings.image_theme {
            settings.background.as_deref().and_then(image_palette)
        } else {
            None
        };
        let saved_themes = load_themes();
        let logo = load_logo_texture(&cc.egui_ctx);
        let theme = apply_image_palette(
            theme_from(settings.kind, settings.accent, settings.density),
            image_palette,
            settings.kind,
        );

        let (eq_settings, crossfade_secs, normalize, eq_presets) = load_audio_settings();
        let eq = Arc::new(Mutex::new(eq_settings));
        st.eq = eq.clone();
        let norm = Arc::new(Mutex::new(NormState {
            enabled: normalize,
            gain: 1.0,
        }));
        st.norm = norm.clone();
        let (hotkeys, hotkey_actions) = Self::setup_media_keys(cc.egui_ctx.clone());
        let mpris = mpris::Mpris::spawn(hotkey_actions.clone(), cc.egui_ctx.clone());

        // Discord Rich Presence (ver `mod discord`).
        let mut presence_status_rx = None;
        let presence = discord_client_id().map(|id| {
            let (status_tx, status_rx) = std::sync::mpsc::channel();
            presence_status_rx = Some(status_rx);
            spawn_presence_worker(id, status_tx)
        });
        let presence_status = if presence.is_some() {
            PresenceStatus::Connecting
        } else {
            PresenceStatus::Disabled
        };

        // Una comprobación diaria de la copia gestionada; nunca bloquea el arranque.
        let mut yt_update_rx = None;
        if yt::auto_update_due() {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(yt::update());
                ctx.request_repaint();
            });
            yt_update_rx = Some(rx);
        }
        let yt_updating = yt_update_rx.is_some();

        let bg_input = settings.background.clone().unwrap_or_default();
        let app = Self {
            theme,
            st,
            path_input: String::new(),
            watch_input: String::new(),
            watch_scan_at: None,
            audio_ok,
            ctx: cc.egui_ctx.clone(),
            yt_ok: yt_dlp_available(),
            yt_version: yt::version(),
            yt_managed: yt::source() == yt::Source::Managed,
            yt_updating,
            yt_update_rx,
            search_input: String::new(),
            search_results: Vec::new(),
            search_rx: None,
            downloading: None,
            download_queue: std::collections::VecDeque::new(),
            download_rx: None,
            import_input: String::new(),
            import_rx: None,
            import_total: 0,
            import_done: 0,
            import_errors: 0,
            import_order: ImportOrder::default(),
            import_cancel: Arc::new(AtomicBool::new(false)),
            status: None,
            presence,
            presence_status,
            presence_status_rx,
            presence_key: None,
            loop_mode: LoopMode::Off,
            shuffle: false,
            shuffle_seed: 0x9E37_79B9_7F4A_7C15,
            playlists: load_playlists(),
            selected_playlist: None,
            new_playlist_name: String::new(),
            // La app abre en Inicio, con lo recién agregado y lo más escuchado.
            view: View::Home,
            now_playing: false,
            fullscreen: false,
            tray: tray::Tray::start(),
            tray_playing: None,
            np_cover: None,
            favorites: load_favorites(),
            sort_mode: 0,
            lyrics_window: false,
            lyrics: lyrics::Lyrics::default(),
            lyrics_status: None,
            lyrics_rx: None,
            lyrics_for: None,
            lyrics_scrolled: None,
            tag_editor: None,
            tag_title: String::new(),
            tag_artist: String::new(),
            tag_album: String::new(),
            tag_cover_input: String::new(),
            tag_cover_bytes: None,
            filter: String::new(),
            thumbs: std::collections::HashMap::new(),
            library_rows_cache: None,
            thumb_rx: None,
            thumb_decoding: false,
            scan_rx: None,
            scan_watched: false,
            cover_rx: None,
            cover_progress: None,
            repair_rx: None,
            repair_done: 0,
            repair_total: 0,
            eq,
            norm,
            eq_window: false,
            eq_presets,
            eq_preset_input: String::new(),
            backup_input: String::new(),
            logged_status: None,
            crossfade_secs,
            _hotkeys: hotkeys,
            hotkey_actions,
            focus_search: false,
            settings,
            appearance_window: false,
            shortcuts_window: false,
            home_customize: false,
            home_anim_at: Some(Instant::now()),
            home_search: String::new(),
            home_flash: None,
            stats_saved_at: None,
            surprise_seen: load_surprise_seen(),
            surprise_active: None,
            confirm: None,
            bg_input,
            bg_texture: None,
            bg_blur: None,
            bg_gif: None,
            bg_video: None,
            bg_loaded: None,
            image_palette,
            logo,
            saved_themes,
            theme_name_input: String::new(),
            theme_import_input: String::new(),
            window_save_at: None,
            queue_sig: 0,
            queue_secs: -1,
            queue_saved_at: None,
            mpris,
            mpris_key: None,
            mpris_at: None,
            sleep_at: None,
            sleep_window: false,
            m3u_input: String::new(),
            selection: Vec::new(),
            selection_anchor: None,
            queue_drag: None,
        };

        // Conectar ya al arrancar y borrar la actividad de una sesión anterior.
        if let Some(tx) = app.presence.as_ref() {
            let _ = tx.send(PresenceCmd::Clear);
        }
        app
    }

    /// Recalcula el tema con los ajustes actuales y los guarda en disco.
    fn refresh_theme(&mut self) {
        self.theme = apply_image_palette(
            theme_from(self.settings.kind, self.settings.accent, self.settings.density),
            self.image_palette,
            self.settings.kind,
        );
        save_settings(&self.settings);
    }

    /// Vuelve a leer los colores de la foto de fondo (o los olvida).
    fn refresh_image_palette(&mut self) {
        self.image_palette = if self.settings.image_theme {
            self.settings.background.as_deref().and_then(image_palette)
        } else {
            None
        };
    }

    /// Activa o desactiva el tema sacado de la foto.
    fn set_image_theme(&mut self, enabled: bool) {
        if enabled && self.settings.background.is_none() {
            self.status = Some(String::from(
                crate::i18n::tr("Elige primero una foto de fondo para tomar sus colores."),
            ));
            return;
        }
        self.settings.image_theme = enabled;
        self.refresh_image_palette();
        self.refresh_theme();
        self.status = Some(
            if enabled {
                crate::i18n::tr("Tema tomado de los colores de la foto.")
            } else {
                crate::i18n::tr("Tema con los colores de siempre.")
            }
            .to_string(),
        );
    }

    fn save_theme(&mut self, requested_name: &str) {
        let base = if requested_name.trim().is_empty() {
            crate::i18n::trf("Tema {}", &[crate::i18n::Arg::Pos(&(self.saved_themes.len() + 1))])
        } else {
            requested_name.trim().to_string()
        };
        let mut final_name = base.clone();
        let mut n = 2;
        while self.saved_themes.iter().any(|t| t.name == final_name) {
            final_name = format!("{} {}", base, n);
            n += 1;
        }
        let saved = SavedTheme {
            name: final_name.clone(),
            kind: self.settings.kind,
            accent: self.settings.accent,
            density: self.settings.density,
            background: self.settings.background.clone(),
            background_opacity: self.settings.background_opacity,
            image_theme: self.settings.image_theme,
        };
        self.saved_themes.push(saved);
        save_themes(&self.saved_themes);
        self.theme_name_input.clear();
        self.status = Some(crate::i18n::trf("Tema «{}» guardado.", &[crate::i18n::Arg::Pos(&(final_name))]));
    }

    fn delete_theme(&mut self, index: usize) {
        if index < self.saved_themes.len() {
            let name = self.saved_themes[index].name.clone();
            self.saved_themes.remove(index);
            save_themes(&self.saved_themes);
            self.status = Some(crate::i18n::trf("Tema «{}» borrado.", &[crate::i18n::Arg::Pos(&(name))]));
        }
    }

    fn apply_saved_theme(&mut self, index: usize) {
        let Some(saved) = self.saved_themes.get(index).cloned() else {
            return;
        };
        self.settings.kind = saved.kind;
        self.settings.accent = saved.accent;
        self.settings.density = saved.density;
        self.settings.background = saved.background.clone();
        self.settings.background_opacity = saved.background_opacity;
        self.settings.image_theme = saved.image_theme;
        self.bg_input = saved.background.clone().unwrap_or_default();
        self.refresh_image_palette();
        self.refresh_theme();
        self.status = Some(crate::i18n::trf("Tema «{}» aplicado.", &[crate::i18n::Arg::Pos(&(saved.name))]));
    }

    fn import_theme(&mut self, requested_name: &str, path: &str) {
        let path = path.trim();
        if path.is_empty() {
            self.status = Some(String::from(crate::i18n::tr("Escribe la ruta de una imagen para importar.")));
            return;
        }
        if !std::path::Path::new(path).is_file() {
            self.status = Some(String::from(crate::i18n::tr("No se encontró esa imagen.")));
            return;
        }
        let base_name = if requested_name.trim().is_empty() {
            std::path::Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(crate::i18n::tr("Tema importado"))
                .to_string()
        } else {
            requested_name.trim().to_string()
        };
        self.settings.background = Some(path.to_string());
        self.settings.image_theme = true;
        self.bg_input = path.to_string();
        self.refresh_image_palette();
        self.refresh_theme();
        let mut final_name = base_name.clone();
        let mut n = 2;
        while self.saved_themes.iter().any(|t| t.name == final_name) {
            final_name = format!("{} {}", base_name, n);
            n += 1;
        }
        let saved = SavedTheme {
            name: final_name.clone(),
            kind: self.settings.kind,
            accent: self.settings.accent,
            density: self.settings.density,
            background: self.settings.background.clone(),
            background_opacity: self.settings.background_opacity,
            image_theme: true,
        };
        self.saved_themes.push(saved);
        save_themes(&self.saved_themes);
        self.theme_name_input.clear();
        self.theme_import_input.clear();
        self.status = Some(crate::i18n::trf("Tema «{}» importado y aplicado.", &[crate::i18n::Arg::Pos(&(final_name))]));
    }

    /// Recuerda tamaño y posición de la ventana (con un pequeño retardo para
    /// no escribir el archivo en cada fotograma).
    fn track_window(&mut self, ctx: &egui::Context) {
        let Some(rect) = ctx.input(|i| i.viewport().inner_rect) else {
            return;
        };
        let next = (rect.left(), rect.top(), rect.width(), rect.height());
        let changed = self
            .settings
            .window
            .map(|old| {
                (old.0 - next.0).abs() > 1.0
                    || (old.1 - next.1).abs() > 1.0
                    || (old.2 - next.2).abs() > 1.0
                    || (old.3 - next.3).abs() > 1.0
            })
            .unwrap_or(true);
        if !changed {
            return;
        }
        let ready = self
            .window_save_at
            .map(|instant| instant.elapsed() > Duration::from_millis(700))
            .unwrap_or(true);
        if ready {
            self.settings.window = Some(next);
            save_settings(&self.settings);
            self.window_save_at = Some(Instant::now());
        }
    }

    // -- Reproducción ------------------------------------------------------

    /// Carpetas que se escanean con el botón principal.
    fn default_folders() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(cwd) = std::env::current_dir() {
            dirs.push(cwd.join("music"));
            dirs.push(cwd);
        }
        if let Some(home) = home_dir() {
            dirs.push(home.join("Music"));
            dirs.push(home.join("music"));
        }
        dirs
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::ScanDefault => {
                self.scan_folders();
            }
            Action::AddFolder(path) => {
                let path = path.trim().to_string();
                if !path.is_empty() {
                    self.st.add_path(Path::new(&path));
                    save_library(&self.st.library);
                }
            }
            Action::WatchFolder(path) => self.watch_folder(&path),
            Action::SetWatchSubfolders(on) => {
                self.settings.watch_subfolders = on;
                save_settings(&self.settings);
                // Se vuelve a escanear ya, para notar el cambio.
                self.watch_scan_at = None;
            }
            Action::UnwatchFolder(index) => self.unwatch_folder(index),
            Action::Select(queue_idx) => {
                self.st.start_track(queue_idx, 0.0);
            }
            Action::PlayPause => self.st.toggle_play(),
            Action::Next => {
                self.note_surprise_skip();
                self.st.next_track();
            }
            Action::Prev => {
                self.note_surprise_skip();
                self.st.prev_track();
            }
            Action::Stop => self.st.stop(),
            Action::Seek(secs) => {
                self.st.seek(secs);
                if let Some(mpris) = self.mpris.as_ref() {
                    mpris.seeked(self.st.elapsed());
                }
            }
            Action::ClearQueue => {
                self.st.stop();
                self.st.queue.clear();
                self.st.queue_position = 0;
            }
            Action::ToggleTheme => {
                self.settings.kind = if self.settings.kind.is_light() {
                    ThemeKind::Dark
                } else {
                    ThemeKind::Light
                };
                self.refresh_theme();
            }
            Action::SetThemeKind(kind) => {
                self.settings.kind = kind;
                self.refresh_theme();
            }
            Action::SetAccent(index) => {
                self.settings.accent = index.min(ACCENTS.len() - 1);
                self.refresh_theme();
            }
            Action::SetDensity(density) => {
                self.settings.density = density;
                self.refresh_theme();
            }
            Action::SetScale(scale) => {
                self.settings.scale = scale.clamp(0.9, 1.5);
                self.ctx.set_zoom_factor(self.settings.scale);
                save_settings(&self.settings);
            }
            Action::SetReduceMotion(enabled) => {
                self.settings.reduce_motion = enabled;
                save_settings(&self.settings);
            }
            Action::SetLang(lang) => {
                self.settings.lang = Some(lang);
                crate::i18n::set_english(lang == Lang::En);
                save_settings(&self.settings);
            }
            Action::SearchYt => self.start_search(),
            Action::PlayYt(index) => self.play_yt(index),
            Action::ImportYt => self.start_import(),
            Action::CancelImport => self.cancel_import(),
            Action::FetchCover(index) => self.fetch_cover(index),
            Action::FetchMissingCovers => self.start_cover_search(None),
            Action::ExportBackup(raw) => self.export_backup(&raw),
            Action::ImportBackup(raw) => self.prepare_import_backup(&raw),
            Action::ConfirmImportBackup(raw) => self.import_backup(&raw),
            Action::UpdateYtdlp => self.start_yt_update(),
            Action::ToggleShuffle => self.shuffle = !self.shuffle,
            Action::SetShuffle(value) => self.shuffle = value,
            Action::SetLoop(mode) => self.loop_mode = mode,
            Action::CycleLoop => self.loop_mode = self.loop_mode.next(),
            Action::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Action::PlayLibrary(index) => self.play_library_index(index),
            Action::AddToPlaylist(index) => self.add_to_playlist(index),
            Action::CreatePlaylist => self.create_playlist(),
            Action::PlayPlaylist(index) => self.play_playlist(index),
            Action::DeletePlaylist(index) => self.delete_playlist(index),
            Action::PlayPlaylistTrack(index, track) => {
                let indices = self.queue_from_playlist(index);
                if indices.is_empty() {
                    self.status = Some(String::from(crate::i18n::tr("La playlist no tiene pistas disponibles.")));
                } else {
                    self.st.queue = indices;
                    self.st.queue_position = 0;
                    let position = track.min(self.st.queue.len() - 1);
                    self.st.start_track(position, 0.0);
                }
            }
            Action::ToggleNowPlaying => {
                self.now_playing = !self.now_playing;
                if self.now_playing {
                    self.lyrics_window = false;
                    self.ensure_np_lyrics();
                }
            }
            Action::ToggleNowQueue => {
                self.settings.now_queue = !self.settings.now_queue;
                save_settings(&self.settings);
            }
            Action::SetView(view) => {
                self.now_playing = false;
                if view == View::Home {
                    self.home_anim_at = Some(Instant::now());
                }
                // La selección múltiple solo tiene sentido en las listas de
                // la biblioteca: al salir de ellas se descarta.
                if !matches!(
                    &view,
                    View::Library
                        | View::Albums
                        | View::Artists
                        | View::Album(_)
                        | View::Artist(_)
                ) {
                    self.selection.clear();
                    self.selection_anchor = None;
                }
                self.view = view;
            }
            Action::OpenPlaylist(index) => {
                self.selected_playlist = Some(index);
                self.view = View::Playlist(index);
            }
            Action::SetVolume(volume) => self.st.set_volume(volume),
            Action::RepairYtTitles => self.start_repair(),
            Action::QueueMoveUp(index) => {
                if index > 0 {
                    self.move_queue_item(index, index - 1);
                }
            }
            Action::QueueMoveDown(index) => {
                if index + 1 < self.st.queue.len() {
                    self.move_queue_item(index, index + 1);
                }
            }
            Action::QueueRemove(index) => self.remove_queue_item(index),
            Action::PlayNext(index) => self.play_next_track(index),
            Action::AddToQueue(index) => self.add_last_to_queue(index),
            Action::QueuePlayNext(position) => {
                if self.st.queue_pin_next(position) {
                    self.status = Some(String::from(crate::i18n::tr("Pista fijada como siguiente.")));
                }
            }
            Action::RemoveFromLibrary(index) => self.remove_from_library(index),
            Action::RemovePlaylistTrack(playlist, track) => {
                self.remove_playlist_track(playlist, track)
            }
            Action::RemoveAlbum(album) => self.remove_album(&album),
            Action::SetBackground(path) => self.set_background(path),
            Action::SetBackgroundOpacity(value) => {
                self.settings.background_opacity = value.clamp(0.05, 1.0);
                save_settings(&self.settings);
            }
            Action::SetImageTheme(enabled) => self.set_image_theme(enabled),
            Action::SaveTheme(name) => self.save_theme(&name),
            Action::DeleteTheme(index) => self.delete_theme(index),
            Action::ApplyTheme(index) => self.apply_saved_theme(index),
            Action::ImportTheme { name, path } => self.import_theme(&name, &path),
            Action::PlayCollection(indices) => {
                if !indices.is_empty() {
                    self.st.queue = indices;
                    self.st.queue_position = 0;
                    self.st.start_track(0, 0.0);
                }
            }
            Action::ExportM3u(path) => self.export_m3u(&path),
            Action::ImportM3u(path) => self.import_m3u(&path),
            Action::SetSleepTimer(minutes) => {
                // Un temporizador nuevo o desactivado vuelve al volumen normal.
                self.st.set_sleep_fade(0.0);
                self.sleep_at = minutes
                    .map(|minutes| Instant::now() + Duration::from_secs(minutes as u64 * 60));
                self.status = Some(match minutes {
                    Some(minutes) => crate::i18n::trf("La música se detendrá en {minutes} min.", &[crate::i18n::Arg::Named("minutes", &(minutes))]),
                    None => String::from(crate::i18n::tr("Temporizador desactivado.")),
                });
            }
            Action::QueueDragStart(index) => self.queue_drag = Some(index),
            Action::QueueDragEnd(index) => {
                if let Some(from) = self.queue_drag.take() {
                    self.reorder_queue(from, index);
                }
            }
            Action::ToggleSelect(index) => self.toggle_selection(index),
            Action::SelectRange(indices) => self.set_selection(indices),
            Action::ClearSelection => {
                self.selection.clear();
                self.selection_anchor = None;
            }
            Action::PlaySelected => self.play_selection(),
            Action::AddSelectedToPlaylist => self.add_selection_to_playlist(),
            Action::RemoveSelected => self.remove_selection(),
            Action::ToggleFavorite(index) => {
                if let Some(entry) = self.st.library.get(index) {
                    let path = entry.path.clone();
                    if !self.favorites.insert(path.clone()) {
                        self.favorites.remove(&path);
                    }
                    save_favorites(&self.favorites);
                }
            }
            Action::Surprise => {
                // Limpia entradas viejas (>7 días).
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let cutoff = now - 7 * 24 * 3600;
                self.surprise_seen.retain(|_, &mut stamp| stamp > cutoff);

                // Nunca volver a sugerir la pista que ya está sonando.
                let playing_path = self.st.current().map(|entry| entry.path.clone());

                // Pool de candidatas: play_count == 0 primero.
                let mut candidates: Vec<usize> = self
                    .st
                    .library
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| {
                        let key = entry.path.to_string_lossy().to_string();
                        let play_count = self.st.plays.get(&key).copied().unwrap_or(0);
                        let recently_surprised = self
                            .surprise_seen
                            .get(&key)
                            .map(|&stamp| stamp > cutoff)
                            .unwrap_or(false);
                        // Excluir reproducidas en las últimas 24 h.
                        let recent_play = self
                            .st
                            .history
                            .iter()
                            .rev()
                            .any(|(stamp, path)| {
                                path == &entry.path && (*stamp as i64) > now - 24 * 3600
                            });
                        play_count == 0
                            && !recently_surprised
                            && !recent_play
                            && Some(&entry.path) != playing_path.as_ref()
                    })
                    .map(|(i, _)| i)
                    .collect();

                // Fallback: las menos reproducidas.
                if candidates.is_empty() {
                    let mut all: Vec<(usize, u64)> = self
                        .st
                        .library
                        .iter()
                        .enumerate()
                        .filter(|(_, entry)| {
                            let key = entry.path.to_string_lossy().to_string();
                            let recently_surprised = self
                                .surprise_seen
                                .get(&key)
                                .map(|&stamp| stamp > cutoff)
                                .unwrap_or(false);
                            let recent_play = self
                                .st
                                .history
                                .iter()
                                .rev()
                                .any(|(stamp, path)| {
                                    path == &entry.path && (*stamp as i64) > now - 24 * 3600
                                });
                            !recently_surprised
                                && !recent_play
                                && Some(&entry.path) != playing_path.as_ref()
                        })
                        .map(|(i, entry)| {
                            let key = entry.path.to_string_lossy().to_string();
                            let count = self.st.plays.get(&key).copied().unwrap_or(0);
                            (i, count)
                        })
                        .collect();
                    all.sort_by_key(|&(_, count)| count);
                    // Tomar las 20% menos reproducidas.
                    let take = (all.len() / 5).max(1);
                    candidates = all.into_iter().take(take).map(|(i, _)| i).collect();
                }

                if candidates.is_empty() {
                    self.status = Some(String::from(
                        crate::i18n::tr("Ya escuchaste todo — ¡buen trabajo!"),
                    ));
                } else {
                    // Selección aleatoria con el RNG del reproductor.
                    let idx = self.rand_index(candidates.len());
                    let lib_index = candidates[idx];
                    let title = self
                        .st
                        .library
                        .get(lib_index)
                        .map(|e| format!("{} — {}", e.title, e.artist))
                        .unwrap_or_else(|| String::from(crate::i18n::tr("pista sorpresa")));
                    // Recordar la pista y la reproducción concreta: si se salta
                    // se marca como vista y no se vuelve a sugerir en 7 días.
                    // Si se escucha entera, el contador de reproducciones la
                    // saca de las candidatas.
                    let path = self.st.library.get(lib_index).map(|e| e.path.clone());
                    self.st.queue = vec![lib_index];
                    self.st.queue_position = 0;
                    if self.st.start_track(0, 0.0) {
                        let generation = self.st.play_gen;
                        self.surprise_active = path.map(|path| (path, generation));
                    } else {
                        self.surprise_active = None;
                    }
                    self.status = Some(crate::i18n::trf("Redescubre: {title}", &[crate::i18n::Arg::Named("title", &(title))]));
                }
            }
            Action::DailyMix => {
                // Clave por día (días desde la época): cambia a medianoche UTC.
                let day_number = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs() / 86_400)
                    .unwrap_or(0);
                let now_date = day_number.to_string();

                let (saved_date, saved_paths) = load_daily_mix();
                let indices: Vec<usize> = if saved_date == now_date && !saved_paths.is_empty() {
                    // Reusar el mix del día si ya existe.
                    saved_paths
                        .iter()
                        .filter_map(|p| {
                            self.st.library.iter().position(|e| &e.path == p)
                        })
                        .collect()
                } else {
                    // Generar nuevo mix.
                    let seed: u64 = day_number;
                    let mut rng_state = seed;
                    let mut shuffle = |len: usize| -> usize {
                        // LCG simple.
                        rng_state = rng_state
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        (rng_state as usize) % len.max(1)
                    };

                    let total = self.st.library.len();
                    if total == 0 {
                        self.status = Some(String::from(crate::i18n::tr("No hay canciones para el mix.")));
                        return;
                    }

                    // Excluir solo el mix de ayer; un mix antiguo no debe
                    // sesgar el de hoy.
                    let yesterday_paths: std::collections::HashSet<PathBuf> =
                        if saved_date == day_number.saturating_sub(1).to_string() {
                            saved_paths.into_iter().collect()
                        } else {
                            std::collections::HashSet::new()
                        };

                    let mut pool: Vec<usize> = (0..total)
                        .filter(|&i| !yesterday_paths.contains(&self.st.library[i].path))
                        .collect();
                    if pool.is_empty() {
                        pool = (0..total).collect();
                    }

                    // Mezclar con Fisher-Yates seeded.
                    for i in (1..pool.len()).rev() {
                        let j = shuffle(i + 1);
                        pool.swap(i, j);
                    }

                    let size = 30.min(pool.len());
                    let selected: Vec<usize> = pool.into_iter().take(size).collect();

                    // Guardar.
                    let paths: Vec<PathBuf> =
                        selected.iter().map(|&i| self.st.library[i].path.clone()).collect();
                    save_daily_mix(&now_date, &paths);

                    selected
                };

                if indices.is_empty() {
                    self.status = Some(String::from(crate::i18n::tr("No se pudo generar el mix.")));
                } else {
                    self.st.queue = indices;
                    self.st.queue_position = 0;
                    self.st.start_track(0, 0.0);
                    self.status = Some(crate::i18n::trf("Mix del día — {} canciones", &[crate::i18n::Arg::Pos(&(self.st.queue.len()))]));
                }
            }
            Action::SetSortMode(mode) => {
                self.sort_mode = mode.min(3);
            }
            Action::ViewLyrics(index) => {
                if let Some(entry) = self.st.library.get(index).cloned() {
                    self.open_lyrics(&entry);
                }
            }
            Action::OpenTagEditor(index) => {
                if let Some(entry) = self.st.library.get(index) {
                    self.tag_title = entry.title.clone();
                    self.tag_artist = entry.artist.clone();
                    self.tag_album = entry.album.clone();
                    self.tag_cover_input.clear();
                    self.tag_cover_bytes = None;
                    self.tag_editor = Some(index);
                }
            }
            Action::SaveTagEditor => {
                if let Some(index) = self.tag_editor {
                    if let Some(entry) = self.st.library.get(index).cloned() {
                        // Si hay ruta de carátula escrita, cárgala ahora.
                        if self.tag_cover_bytes.is_none() && !self.tag_cover_input.trim().is_empty() {
                            match std::fs::read(self.tag_cover_input.trim()) {
                                Ok(bytes) => self.tag_cover_bytes = Some(bytes),
                                Err(err) => {
                                    self.status = Some(crate::i18n::trf("No se pudo leer la carátula: {err}", &[crate::i18n::Arg::Named("err", &(err))]));
                                }
                            }
                        }
                        let cover = self.tag_cover_bytes.as_deref();
                        let result = write_basic_tags(
                            &entry.path,
                            &self.tag_title,
                            &self.tag_artist,
                            &self.tag_album,
                            cover,
                        );
                        match result {
                            Ok(()) => {
                                if let Some(e) = self.st.library.get_mut(index) {
                                    e.title = self.tag_title.clone();
                                    e.artist = self.tag_artist.clone();
                                    e.album = self.tag_album.clone();
                                    if self.tag_cover_bytes.is_some() {
                                        e.cover = self.tag_cover_bytes.clone();
                                    }
                                }
                                self.thumbs.remove(&entry.path);
                                self.library_rows_cache = None;
                                self.status = Some(String::from(crate::i18n::tr("Etiquetas guardadas.")));
                                self.tag_editor = None;
                            }
                            Err(err) => {
                                self.status = Some(crate::i18n::trf("No se pudo guardar: {err}", &[crate::i18n::Arg::Named("err", &(err))]));
                            }
                        }
                    }
                }
            }
            Action::CloseTagEditor => {
                self.tag_editor = None;
            }
        }
    }

    /// Guarda la cola como lista M3U (con duración y título en #EXTINF).
    fn export_m3u(&mut self, path: &str) {
        if self.st.queue.is_empty() {
            self.status = Some(String::from(crate::i18n::tr("La cola está vacía: no hay nada que exportar.")));
            return;
        }
        let mut target = if path.trim().is_empty() {
            data_dir().join("cola.m3u")
        } else {
            expand_tilde(path.trim())
        };
        if target.extension().is_none() {
            target.set_extension("m3u");
        }
        let (text, count) = m3u_text(&self.st.library, &self.st.queue);
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        match std::fs::write(&target, text) {
            Ok(()) => {
                self.m3u_input = target.to_string_lossy().into_owned();
                self.status = Some(crate::i18n::trf("{count} pistas exportadas a {}", &[crate::i18n::Arg::Pos(&(target.display())), crate::i18n::Arg::Named("count", &(count))]));
            }
            Err(err) => {
                self.status = Some(crate::i18n::trf("No se pudo escribir la lista: {err}", &[crate::i18n::Arg::Named("err", &(err))]));
            }
        }
    }

    /// Añade a la cola las pistas de una lista M3U (rutas relativas a la lista).
    fn import_m3u(&mut self, path: &str) {
        let raw = path.trim();
        if raw.is_empty() {
            self.status = Some(String::from(
                crate::i18n::tr("Escribe la ruta de una lista .m3u para añadirla a la cola."),
            ));
            return;
        }
        let source = expand_tilde(raw);
        let text = match std::fs::read_to_string(&source) {
            Ok(text) => text,
            Err(err) => {
                self.status = Some(crate::i18n::trf("No se pudo leer la lista: {err}", &[crate::i18n::Arg::Named("err", &(err))]));
                return;
            }
        };
        let base = source.parent().map(Path::to_path_buf);
        let mut added = 0;
        let mut missing = 0;
        for track in parse_m3u(&text, base.as_deref()) {
            let index = match self.st.library.iter().position(|entry| entry.path == track) {
                Some(index) => Some(index),
                None => metadata_from_path(&track).map(|entry| {
                    self.st.library.push(entry);
                    self.st.library.len() - 1
                }),
            };
            match index {
                Some(index) => {
                    if !self.st.queue.contains(&index) {
                        self.st.queue.push(index);
                        added += 1;
                    }
                }
                None => missing += 1,
            }
        }
        if added > 0 {
            save_library(&self.st.library);
        }
        self.status = Some(match (added, missing) {
            (0, 0) => String::from(crate::i18n::tr("La lista no tenía pistas nuevas.")),
            (0, missing) => crate::i18n::trf("No se pudo leer ninguna de las {missing} pistas de la lista.", &[crate::i18n::Arg::Named("missing", &(missing))]),
            (added, 0) => crate::i18n::trf("{added} pistas añadidas a la cola.", &[crate::i18n::Arg::Named("added", &(added))]),
            (added, missing) => {
                crate::i18n::trf("{added} pistas añadidas a la cola ({missing} no encontradas).", &[crate::i18n::Arg::Named("added", &(added)), crate::i18n::Arg::Named("missing", &(missing))])
            }
        });
        self.m3u_input = source.to_string_lossy().into_owned();
    }

    /// Mueve una pista de la cola a otra posición sin cambiar la que suena.
    fn reorder_queue(&mut self, from: usize, to: usize) {
        let len = self.st.queue.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let playing = self.st.queue.get(self.st.queue_position).copied();
        let item = self.st.queue.remove(from);
        self.st.queue.insert(to, item);
        if let Some(lib) = playing {
            if let Some(position) = self.st.queue.iter().position(|&index| index == lib) {
                self.st.queue_position = position;
            }
        }
    }

    /// Marca o desmarca una pista (Ctrl+clic).
    fn toggle_selection(&mut self, index: usize) {
        if index >= self.st.library.len() {
            return;
        }
        if let Some(position) = self.selection.iter().position(|&value| value == index) {
            self.selection.remove(position);
        } else {
            self.selection.push(index);
        }
        self.selection_anchor = Some(index);
    }

    /// Sustituye la selección por un rango de pistas (Mayús+clic).
    fn set_selection(&mut self, indices: Vec<usize>) {
        self.selection = indices
            .into_iter()
            .filter(|&index| index < self.st.library.len())
            .collect();
        self.selection_anchor = self.selection.last().copied();
    }

    fn play_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let count = self.selection.len();
        self.st.queue = self.selection.clone();
        self.st.queue_position = 0;
        self.st.start_track(0, 0.0);
        self.status = Some(crate::i18n::trf("Reproduciendo {count} pistas seleccionadas.", &[crate::i18n::Arg::Named("count", &(count))]));
    }

    fn add_selection_to_playlist(&mut self) {
        let Some(playlist_idx) = self.selected_playlist else {
            self.status = Some(String::from(crate::i18n::tr("Selecciona una playlist en el panel lateral.")));
            return;
        };
        let paths: Vec<PathBuf> = self
            .selection
            .iter()
            .filter_map(|&index| self.st.library.get(index).map(|entry| entry.path.clone()))
            .collect();
        if paths.is_empty() {
            return;
        }
        let mut added = 0;
        if let Some(playlist) = self.playlists.get_mut(playlist_idx) {
            for path in paths {
                if !playlist.paths.contains(&path) {
                    playlist.paths.push(path);
                    added += 1;
                }
            }
        }
        if added > 0 {
            save_playlists(&self.playlists);
            self.status = Some(crate::i18n::trf("{added} pistas añadidas a la playlist.", &[crate::i18n::Arg::Named("added", &(added))]));
        } else {
            self.status = Some(String::from(crate::i18n::tr("Esas pistas ya estaban en la playlist.")));
        }
    }

    fn remove_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let removed: std::collections::HashSet<PathBuf> = self
            .selection
            .iter()
            .filter_map(|&index| self.st.library.get(index).map(|entry| entry.path.clone()))
            .collect();
        self.selection.clear();
        self.selection_anchor = None;
        self.drop_tracks(&removed);
        self.status = Some(crate::i18n::trf("{} pistas quitadas de la biblioteca.", &[crate::i18n::Arg::Pos(&(removed.len()))]));
    }

    /// Intercambia dos pistas de la cola manteniendo sonando la misma.
    fn move_queue_item(&mut self, from: usize, to: usize) {
        let len = self.st.queue.len();
        if from >= len || to >= len {
            return;
        }
        let playing = self.st.queue.get(self.st.queue_position).copied();
        self.st.queue.swap(from, to);
        if let Some(lib) = playing {
            if let Some(position) = self.st.queue.iter().position(|&index| index == lib) {
                self.st.queue_position = position;
            }
        }
    }

    /// Quita una pista de la cola; si era la que sonaba, detiene la música.
    fn remove_queue_item(&mut self, index: usize) {
        if index >= self.st.queue.len() {
            return;
        }
        let playing = self.st.queue.get(self.st.queue_position).copied();
        let removed = self.st.queue.remove(index);
        if Some(removed) == playing {
            self.st.stop();
            self.st.queue_position = self.st.queue_position.min(self.st.queue.len().saturating_sub(1));
        } else if index < self.st.queue_position {
            self.st.queue_position -= 1;
        }
        if self.st.queue_position >= self.st.queue.len() {
            self.st.queue_position = 0;
        }
    }

    /// «Reproducir a continuación»: pone la pista justo detrás de la que
    /// suena. Si la cola está vacía, la reproduce.
    fn play_next_track(&mut self, library_idx: usize) {
        let Some(entry) = self.st.library.get(library_idx) else {
            return;
        };
        let title = entry.title.clone();
        if self.st.queue.is_empty() {
            self.st.queue.push(library_idx);
            self.st.queue_position = 0;
            if !self.st.start_track(0, 0.0) {
                self.status = Some(crate::i18n::trf("«{title}» será la primera de la cola.", &[crate::i18n::Arg::Named("title", &(title))]));
            }
            return;
        }
        if self.st.queue_play_next(library_idx) {
            self.status = Some(crate::i18n::trf("«{title}» se reproducirá a continuación.", &[crate::i18n::Arg::Named("title", &(title))]));
        } else {
            self.status = Some(crate::i18n::trf("«{title}» ya está sonando.", &[crate::i18n::Arg::Named("title", &(title))]));
        }
    }

    /// «Añadir al final»: suma la pista a la cola si no está ya.
    fn add_last_to_queue(&mut self, library_idx: usize) {
        let Some(entry) = self.st.library.get(library_idx) else {
            return;
        };
        let title = entry.title.clone();
        if self.st.queue_add_last(library_idx) {
            self.status = Some(crate::i18n::trf("«{title}» añadida al final de la cola.", &[crate::i18n::Arg::Named("title", &(title))]));
        } else {
            self.status = Some(crate::i18n::trf("«{title}» ya está en la cola.", &[crate::i18n::Arg::Named("title", &(title))]));
        }
    }

    /// Quita pistas de la biblioteca sin borrar los archivos del disco: la
    /// cola se rearma por ruta y, si sonaba una de ellas, se detiene.
    fn drop_tracks(&mut self, removed: &std::collections::HashSet<PathBuf>) {
        if removed.is_empty() {
            return;
        }
        let old_paths: Vec<PathBuf> = self.st.library.iter().map(|e| e.path.clone()).collect();
        let playing = self.st.current().map(|e| e.path.clone());
        let keep: Vec<LibraryEntry> = self
            .st
            .library
            .iter()
            .filter(|entry| !removed.contains(&entry.path))
            .cloned()
            .collect();
        let index_of: std::collections::HashMap<PathBuf, usize> = keep
            .iter()
            .enumerate()
            .map(|(index, entry)| (entry.path.clone(), index))
            .collect();
        let queue: Vec<usize> = self
            .st
            .queue
            .iter()
            .filter_map(|&old| old_paths.get(old))
            .filter_map(|path| index_of.get(path).copied())
            .collect();

        self.st.library = keep;
        self.st.queue = queue;

        match playing {
            Some(path) if removed.contains(&path) => {
                self.st.stop();
                self.st.queue_position = 0;
            }
            Some(path) => {
                let position = self.st.queue.iter().position(|&index| {
                    self.st
                        .library
                        .get(index)
                        .map(|entry| entry.path == path)
                        .unwrap_or(false)
                });
                self.st.queue_position = position.unwrap_or(0);
            }
            None => self.st.queue_position = 0,
        }
        self.st.queue_position = self
            .st
            .queue_position
            .min(self.st.queue.len().saturating_sub(1));

        for path in removed {
            self.thumbs.remove(path);
        }
        save_library(&self.st.library);
    }

    fn remove_from_library(&mut self, index: usize) {
        let Some(entry) = self.st.library.get(index) else {
            return;
        };
        let mut removed = std::collections::HashSet::new();
        removed.insert(entry.path.clone());
        self.drop_tracks(&removed);
        self.library_rows_cache = None;
        self.status = Some(String::from(crate::i18n::tr("Canción quitada de la biblioteca.")));
    }

    fn remove_playlist_track(&mut self, playlist: usize, track: usize) {
        let Some(entry) = self.playlists.get_mut(playlist) else {
            return;
        };
        if track >= entry.paths.len() {
            return;
        }
        entry.paths.remove(track);
        save_playlists(&self.playlists);
        self.status = Some(String::from(crate::i18n::tr("Pista quitada de la playlist.")));
    }

    fn remove_album(&mut self, album: &str) {
        let label = |entry: &LibraryEntry| {
            let value = entry.album.trim();
            if value.is_empty() {
                String::from(crate::i18n::tr("Sin álbum"))
            } else {
                value.to_string()
            }
        };
        let removed: std::collections::HashSet<PathBuf> = self
            .st
            .library
            .iter()
            .filter(|entry| label(entry) == album)
            .map(|entry| entry.path.clone())
            .collect();
        if removed.is_empty() {
            return;
        }
        let count = removed.len();
        self.drop_tracks(&removed);
        if self.view == View::Album(album.to_string()) {
            self.view = View::Albums;
        }
        self.status = Some(crate::i18n::trf("{count} canciones quitadas de la biblioteca.", &[crate::i18n::Arg::Named("count", &(count))]));
    }

    /// Aplica o quita la foto de fondo; la textura se recarga en `update`.
    fn set_background(&mut self, path: Option<String>) {
        match path {
            Some(value) if !value.trim().is_empty() => {
                let path = PathBuf::from(value.trim());
                if !path.is_file() {
                    self.status = Some(String::from(crate::i18n::tr("No se encontró ese archivo.")));
                    return;
                }
                self.settings.background = Some(path.to_string_lossy().into_owned());
                // Al elegir una foto se toman también sus colores como tema;
                // se pueden desactivar en Apariencia.
                self.settings.image_theme = true;
                self.bg_input = self.settings.background.clone().unwrap_or_default();
                self.status = Some(String::from(crate::i18n::tr("Fondo aplicado.")));
            }
            _ => {
                self.settings.background = None;
                self.bg_input.clear();
                self.status = Some(String::from(crate::i18n::tr("Fondo quitado.")));
            }
        }
        self.refresh_image_palette();
        self.refresh_theme();
    }

    /// Guarda la cola y el punto de escucha cuando cambian (retoma la sesión
    /// al reabrir). Con audio sonando se limita a una escritura cada 3 s.
    fn persist_queue(&mut self) {
        use std::hash::{Hash, Hasher};
        let paused = !self.st.playing;
        let secs = self.st.elapsed().max(0.0);
        let due = self
            .queue_saved_at
            .map(|at| at.elapsed() >= Duration::from_secs(3))
            .unwrap_or(true)
            || paused;
        let bucket = if due { secs.floor() as i64 } else { self.queue_secs };

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.st.queue_position.hash(&mut hasher);
        paused.hash(&mut hasher);
        bucket.hash(&mut hasher);
        for &index in &self.st.queue {
            if let Some(entry) = self.st.library.get(index) {
                entry.path.hash(&mut hasher);
            }
        }
        let signature = hasher.finish();
        if signature == self.queue_sig {
            return;
        }
        self.queue_sig = signature;
        self.queue_secs = bucket;
        self.queue_saved_at = Some(Instant::now());

        let paths: Vec<PathBuf> = self
            .st
            .queue
            .iter()
            .filter_map(|&index| self.st.library.get(index).map(|entry| entry.path.clone()))
            .collect();
        save_queue(&SavedQueue {
            paths,
            position: self.st.queue_position,
            secs,
            paused,
        });
    }

    /// Registra las teclas multimedia del teclado como atajos globales.
    ///
    /// El gestor avisa del evento desde su propio hilo: ahí se guarda la acción
    /// y se pide repintar, para que funcione aunque la ventana esté minimizada.
    fn setup_media_keys(
        ctx: egui::Context,
    ) -> (Option<MediaKeyManager>, Arc<Mutex<Vec<Action>>>) {
        let pending = Arc::new(Mutex::new(Vec::new()));
        let Ok(manager) = GlobalHotKeyManager::new() else {
            return (None, pending);
        };
        let mut map = Vec::new();
        for (code, action) in [
            (Code::MediaPlayPause, Action::PlayPause),
            (Code::MediaTrackNext, Action::Next),
            (Code::MediaTrackPrevious, Action::Prev),
            (Code::MediaStop, Action::Stop),
        ] {
            let hotkey = HotKey::new(None, code);
            if manager.register(hotkey).is_ok() {
                map.push((hotkey.id(), action));
            }
        }
        if map.is_empty() {
            return (None, pending);
        }

        let queue = pending.clone();
        let map = Arc::new(map);
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state != HotKeyState::Pressed {
                return;
            }
            if let Some((_, action)) = map.iter().find(|(id, _)| *id == event.id) {
                if let Ok(mut items) = queue.lock() {
                    items.push(action.clone());
                }
                ctx.request_repaint();
            }
        }));
        (Some(manager), pending)
    }

    /// Acciones pedidas por las teclas multimedia (aunque la ventana no tenga foco).
    fn poll_media_keys(&self) -> Vec<Action> {
        let mut actions = Vec::new();
        if self._hotkeys.is_none() {
            return actions;
        }
        if let Ok(mut pending) = self.hotkey_actions.lock() {
            actions.append(&mut pending);
        }
        actions
    }

    /// Atajos de teclado dentro de la ventana.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.memory(|memory| memory.focused().is_some());
        let (
            space,
            next,
            prev,
            louder,
            quieter,
            focus,
            forward,
            back,
            jump,
            shuffle_key,
            loop_key,
            theme_key,
            view_key,
            help,
            fullscreen_key,
            escape,
        ) = ctx.input(|input| {
            let command = input.modifiers.command;
            let plain = !command && !input.modifiers.alt;
            let typed = |key: egui::Key| plain && input.key_pressed(key);
            (
                input.key_pressed(egui::Key::Space),
                command && input.key_pressed(egui::Key::ArrowRight),
                command && input.key_pressed(egui::Key::ArrowLeft),
                command && input.key_pressed(egui::Key::ArrowUp),
                command && input.key_pressed(egui::Key::ArrowDown),
                command && input.key_pressed(egui::Key::F),
                plain && input.key_pressed(egui::Key::ArrowRight),
                plain && input.key_pressed(egui::Key::ArrowLeft),
                input.modifiers.shift,
                typed(egui::Key::S),
                typed(egui::Key::R),
                typed(egui::Key::T),
                [
                    (egui::Key::Num1, View::Home),
                    (egui::Key::Num2, View::Library),
                    (egui::Key::Num3, View::Albums),
                    (egui::Key::Num4, View::Artists),
                    (egui::Key::Num5, View::Queue),
                    (egui::Key::Num6, View::History),
                ]
                .into_iter()
                .find(|(key, _)| typed(*key))
                .map(|(_, view)| view),
                input.key_pressed(egui::Key::F1),
                input.key_pressed(egui::Key::F11),
                input.key_pressed(egui::Key::Escape),
            )
        });

        if focus {
            self.focus_search = true;
        }
        if typing {
            return;
        }

        if escape {
            match escape_action(self.fullscreen, self.now_playing) {
                EscapeAction::LeaveFullscreen => {
                    self.fullscreen = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                }
                EscapeAction::CloseNowPlaying => self.now_playing = false,
                EscapeAction::None => {}
            }
            self.eq_window = false;
            self.shortcuts_window = false;
        }
        if fullscreen_key {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }
        if help {
            self.shortcuts_window = !self.shortcuts_window;
        }
        if let Some(view) = view_key {
            self.apply(Action::SetView(view));
        }
        if shuffle_key {
            self.apply(Action::ToggleShuffle);
        }
        if loop_key {
            self.apply(Action::CycleLoop);
        }
        if theme_key {
            self.apply(Action::ToggleTheme);
        }
        if space {
            self.st.toggle_play();
        }
        if next {
            self.st.next_track();
        }
        if prev {
            self.st.prev_track();
        }
        if forward {
            let step = if jump { 30.0 } else { 5.0 };
            self.apply(Action::Seek(self.st.elapsed() + step));
        }
        if back {
            let step = if jump { 30.0 } else { 5.0 };
            self.apply(Action::Seek((self.st.elapsed() - step).max(0.0)));
        }
        if louder {
            self.st.set_volume(self.st.volume + 0.05);
        }
        if quieter {
            self.st.set_volume(self.st.volume - 0.05);
        }
    }

    /// Fundido cruzado automático al final de cada pista (si está activado).
    fn maybe_crossfade(&mut self) {
        if self.crossfade_secs < 0.5
            || self.st.fade.is_some()
            || !self.st.playing
            || self.loop_mode == LoopMode::One
            || self.st.queue.len() < 2
        {
            return;
        }
        let duration = self.st.duration();
        let window = self.crossfade_secs as f64;
        if duration <= window + 1.0 {
            return;
        }
        let remaining = duration - self.st.elapsed();
        if remaining > window || remaining < 0.0 {
            return;
        }
        let next = if self.shuffle {
            self.random_queue_index()
        } else if self.st.queue_position + 1 < self.st.queue.len() {
            self.st.queue_position + 1
        } else if self.loop_mode == LoopMode::All {
            0
        } else {
            return;
        };
        let secs = remaining.clamp(0.6, window) as f32;
        self.st.start_crossfade(next, secs);
    }

    /// Pistas del caché de YouTube a las que les falta el nombre real.
    fn pending_yt_repairs(&self) -> Vec<(PathBuf, String)> {
        self.st
            .library
            .iter()
            .filter_map(|entry| {
                let id = entry
                    .yt_id
                    .clone()
                    .or_else(|| yt_cached_id(&entry.path))?;
                let title_is_id = entry.title.trim() == id;
                let artist_missing = entry.artist.trim().is_empty()
                    || entry.artist.eq_ignore_ascii_case("desconocido")
                    || entry.artist.eq_ignore_ascii_case("unknown");
                if title_is_id || artist_missing {
                    Some((entry.path.clone(), id))
                } else {
                    None
                }
            })
            .collect()
    }

    fn start_repair(&mut self) {
        if self.repair_rx.is_some() || !self.yt_ok {
            return;
        }
        let targets = self.pending_yt_repairs();
        if targets.is_empty() {
            self.status = Some(String::from(
                crate::i18n::tr("No hay títulos pendientes: todo tiene nombre y artista."),
            ));
            return;
        }

        let total = targets.len();
        self.repair_done = 0;
        self.repair_total = total;
        self.status = Some(crate::i18n::trf("Reparando títulos… (0/{total})", &[crate::i18n::Arg::Named("total", &(total))]));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut failed = 0;
            for (path, id) in targets {
                match yt_metadata(&id) {
                    Some((title, artist)) => {
                        write_sidecar_meta(&path, &title, &artist);
                        let _ = tx.send(RepairMsg::Track {
                            path,
                            id,
                            title,
                            artist,
                        });
                    }
                    None => failed += 1,
                }
            }
            let _ = tx.send(RepairMsg::Finished { failed });
        });
        self.repair_rx = Some(rx);
    }

    fn poll_repair(&mut self) {
        let Some(rx) = &self.repair_rx else {
            return;
        };
        let mut finished = None;
        loop {
            match rx.try_recv() {
                Ok(RepairMsg::Track {
                    path,
                    id,
                    title,
                    artist,
                }) => {
                    if let Some(entry) = self.st.library.iter_mut().find(|e| e.path == path) {
                        entry.title = title;
                        entry.artist = artist;
                        entry.yt_id = Some(id);
                    }
                    self.repair_done += 1;
                    self.status = Some(crate::i18n::trf("Reparando títulos… ({}/{})", &[crate::i18n::Arg::Pos(&(self.repair_done)), crate::i18n::Arg::Pos(&(self.repair_total))]));
                }
                Ok(RepairMsg::Finished { failed }) => {
                    finished = Some(failed);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = Some(0);
                    break;
                }
            }
        }
        if let Some(failed) = finished {
            self.repair_rx = None;
            save_library(&self.st.library);
            self.status = Some(if failed > 0 {
                crate::i18n::trf("Títulos actualizados ({failed} pistas sin datos en YouTube)", &[crate::i18n::Arg::Named("failed", &(failed))])
            } else {
                String::from(crate::i18n::tr("Títulos actualizados"))
            });
        }
    }

    /// Índices de biblioteca que forman una playlist (añadiendo lo que falte).
    fn queue_from_playlist(&mut self, index: usize) -> Vec<usize> {
        let Some(playlist) = self.playlists.get(index).cloned() else {
            return Vec::new();
        };
        let mut indices = Vec::new();
        for path in playlist.paths {
            let library_idx = match self.st.library.iter().position(|e| e.path == path) {
                Some(idx) => Some(idx),
                None => metadata_from_path(&path).map(|entry| {
                    self.st.library.push(entry);
                    self.st.library.len() - 1
                }),
            };
            if let Some(idx) = library_idx {
                indices.push(idx);
            }
        }
        if !indices.is_empty() {
            save_library(&self.st.library);
        }
        indices
    }

    // -- Biblioteca y playlists ---------------------------------------------

    /// Reproduce una pista de la biblioteca, añadiéndola a la cola si falta.
    fn play_library_index(&mut self, library_idx: usize) {
        if self.st.library.get(library_idx).is_none() {
            return;
        }
        let queue_idx = match self.st.queue.iter().position(|&i| i == library_idx) {
            Some(index) => index,
            None => {
                self.st.queue.push(library_idx);
                self.st.queue.len() - 1
            }
        };
        self.st.start_track(queue_idx, 0.0);
    }

    fn add_to_playlist(&mut self, library_idx: usize) {
        let Some(playlist_idx) = self.selected_playlist else {
            self.status = Some(String::from(
                crate::i18n::tr("Crea o selecciona una playlist antes de añadir canciones."),
            ));
            return;
        };
        let Some(entry) = self.st.library.get(library_idx) else {
            return;
        };
        let path = entry.path.clone();

        let mut changed = false;
        if let Some(playlist) = self.playlists.get_mut(playlist_idx) {
            if !playlist.paths.contains(&path) {
                playlist.paths.push(path);
                changed = true;
            }
        }
        if changed {
            save_playlists(&self.playlists);
            self.status = Some(String::from(crate::i18n::tr("Canción añadida a la playlist.")));
        }
    }

    fn create_playlist(&mut self) {
        let name = self.new_playlist_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        if self.playlists.iter().any(|playlist| playlist.name == name) {
            self.status = Some(String::from(crate::i18n::tr("Ya existe una playlist con ese nombre.")));
            return;
        }
        self.playlists.push(Playlist {
            name,
            paths: Vec::new(),
        });
        self.selected_playlist = Some(self.playlists.len() - 1);
        self.view = View::Playlist(self.playlists.len() - 1);
        self.new_playlist_name.clear();
        save_playlists(&self.playlists);
    }

    fn delete_playlist(&mut self, index: usize) {
        if index >= self.playlists.len() {
            return;
        }
        self.playlists.remove(index);
        self.selected_playlist = if self.playlists.is_empty() {
            None
        } else {
            Some(index.min(self.playlists.len() - 1))
        };
        self.view = match self.view.clone() {
            View::Playlist(v) if v == index => View::Library,
            View::Playlist(v) if v > index => View::Playlist(v - 1),
            other => other,
        };
        save_playlists(&self.playlists);
    }

    fn play_playlist(&mut self, index: usize) {
        if self.playlists.get(index).is_none() {
            return;
        }
        let indices = self.queue_from_playlist(index);
        if indices.is_empty() {
            self.status = Some(String::from(crate::i18n::tr("La playlist no tiene pistas disponibles.")));
            return;
        }
        self.st.queue = indices;
        self.st.queue_position = 0;
        self.st.start_track(0, 0.0);
    }

    /// Siguiente número pseudoaleatorio (xorshift) convertido a índice `0..len`.
    fn rand_index(&mut self, len: usize) -> usize {
        if len == 0 {
            return 0;
        }
        let mut x = self.shuffle_seed ^ (now_ms() as u64).rotate_left(17);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.shuffle_seed = x;
        (x % len as u64) as usize
    }

    /// Si el usuario salta la pista que puso "Sorpresa", se marca como vista
    /// para no volver a sugerirla en 7 días.
    fn note_surprise_skip(&mut self) {
        let Some((active, generation)) = self.surprise_active.take() else {
            return;
        };
        // Solo cuenta como salto la misma reproducción que inició Sorpresa: si
        // el usuario ya cambió de pista y vuelve a ella más tarde, no se marca.
        let same_track = self.st.current().map(|entry| &entry.path) == Some(&active);
        if self.st.play_gen == generation && same_track {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            self.surprise_seen
                .insert(active.to_string_lossy().to_string(), now);
            save_surprise_seen(&self.surprise_seen);
        }
    }

    /// Índice aleatorio distinto del actual.
    fn random_queue_index(&mut self) -> usize {
        let len = self.st.queue.len();
        if len <= 1 {
            return 0;
        }
        let mut x = self.shuffle_seed ^ (now_ms() as u64).rotate_left(17);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.shuffle_seed = x;
        let pick = (x % len as u64) as usize;
        if pick == self.st.queue_position {
            (pick + 1) % len
        } else {
            pick
        }
    }

    /// Decide qué hacer cuando una pista termina (repetir, aleatorio, parar).
    fn handle_track_end(&mut self) {
        let finished = self.st.playing
            && self
                .st
                .sink
                .as_ref()
                .map(|sink| sink.empty())
                .unwrap_or(false);
        if !finished {
            return;
        }

        match self.loop_mode {
            LoopMode::One => {
                let position = self.st.queue_position;
                self.st.start_track(position, 0.0);
            }
            LoopMode::Off | LoopMode::All => {
                if self.shuffle {
                    let next = self.random_queue_index();
                    self.st.start_track(next, 0.0);
                } else if self.st.queue_position + 1 < self.st.queue.len() {
                    self.st.next_track();
                } else if self.loop_mode == LoopMode::All {
                    self.st.start_track(0, 0.0);
                } else {
                    self.st.stop();
                }
            }
        }
    }

    // -- YouTube Music -----------------------------------------------------

    /// Actualiza (o instala) la copia gestionada de yt-dlp en segundo plano.
    fn start_yt_update(&mut self) {
        if self.yt_update_rx.is_some() {
            return;
        }
        self.yt_updating = true;
        self.status = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(yt::update());
            ctx.request_repaint();
        });
        self.yt_update_rx = Some(rx);
    }

    fn poll_yt_update(&mut self) {
        let Some(rx) = self.yt_update_rx.as_ref() else {
            return;
        };
        let message = match rx.try_recv() {
            Ok(message) => message,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.yt_update_rx = None;
                self.yt_updating = false;
                return;
            }
        };
        self.yt_update_rx = None;
        self.yt_updating = false;
        match message {
            Ok(update) => {
                self.yt_ok = true;
                self.yt_managed = yt::managed_path().is_file();
                self.yt_version = Some(update.new.clone());
                if update.old.as_deref() != Some(update.new.as_str()) {
                    self.status = Some(match update.old {
                        Some(old) => crate::i18n::trf("yt-dlp actualizado de {old} a {}", &[crate::i18n::Arg::Pos(&(update.new)), crate::i18n::Arg::Named("old", &(old))]),
                        None => crate::i18n::trf("yt-dlp instalado: versión {}", &[crate::i18n::Arg::Pos(&(update.new))]),
                    });
                }
            }
            Err(err) => {
                self.yt_ok = yt::installed();
                self.status = Some(crate::i18n::trf("no se pudo actualizar yt-dlp: {err}", &[crate::i18n::Arg::Named("err", &(err))]));
            }
        }
    }

    fn start_search(&mut self) {
        let query = self.search_input.trim().to_string();
        if query.is_empty() || self.searching() {
            return;
        }
        if !self.yt_ok {
            self.status = Some(String::from(
                crate::i18n::tr("yt-dlp no está disponible: pulsa «Descargar yt-dlp» en YouTube Music."),
            ));
            return;
        }
        self.status = None;

        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(yt_search(&query));
            ctx.request_repaint();
        });
        self.search_rx = Some(rx);
    }

    fn searching(&self) -> bool {
        self.search_rx.is_some()
    }

    fn poll_search(&mut self) {
        let Some(rx) = self.search_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(results)) => {
                self.search_results = results;
                self.search_rx = None;
            }
            Ok(Err(err)) => {
                self.status = Some(err);
                self.search_rx = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.search_rx = None,
        }
    }

    /// Pide un resultado de búsqueda: lo descarga (o reutiliza el archivo ya
    /// cacheado) y lo añade a la cola, sin empezar a reproducirlo. Si ya hay
    /// descargas, la petición espera su turno en vez de perderse.
    fn play_yt(&mut self, index: usize) {
        let Some(result) = self.search_results.get(index).cloned() else {
            return;
        };
        let title = result.title.clone();

        // Ya descargada antes: se registra en la cola y no se vuelve a bajar.
        if let Some(path) = self
            .st
            .library
            .iter()
            .find(|entry| entry.yt_id.as_deref() == Some(result.id.as_str()))
            .map(|entry| entry.path.clone())
        {
            self.register_yt_track(result, path);
            self.status = Some(crate::i18n::trf("«{title}» ya estaba descargada y se añadió a la cola.", &[crate::i18n::Arg::Named("title", &(title))]));
            return;
        }

        let cached = yt_cache_path(&result.id);
        if cached.is_file() {
            self.register_yt_track(result, cached);
            self.status = Some(crate::i18n::trf("«{title}» añadida a la cola.", &[crate::i18n::Arg::Named("title", &(title))]));
            return;
        }

        let already_queued = self
            .downloading
            .as_ref()
            .map(|current| current.id == result.id)
            .unwrap_or(false)
            || self.download_queue.iter().any(|item| item.id == result.id);
        if already_queued {
            self.status = Some(crate::i18n::trf("«{title}» ya está en la cola de descargas.", &[crate::i18n::Arg::Named("title", &(title))]));
            return;
        }

        self.download_queue.push_back(result);
        self.status = Some(crate::i18n::trf("«{title}» en cola para descargar…", &[crate::i18n::Arg::Named("title", &(title))]));
        self.start_next_download();
    }

    /// Lanza la siguiente descarga pendiente si no hay ninguna en curso.
    fn start_next_download(&mut self) {
        if self.download_rx.is_some() {
            return;
        }
        let Some(result) = self.download_queue.pop_front() else {
            return;
        };
        self.status = Some(crate::i18n::trf("Descargando «{}»…", &[crate::i18n::Arg::Pos(&(result.title))]));
        self.downloading = Some(result.clone());

        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        let video_id = result.id.clone();
        std::thread::spawn(move || {
            let _ = tx.send(yt_fetch(&video_id).map(|path| (result, path)));
            ctx.request_repaint();
        });
        self.download_rx = Some(rx);
    }

    fn poll_download(&mut self) {
        let Some(rx) = self.download_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok((result, path))) => {
                self.download_rx = None;
                self.downloading = None;
                let title = result.title.clone();
                self.register_yt_track(result, path);
                self.status = Some(crate::i18n::trf("«{title}» descargada y añadida a la cola.", &[crate::i18n::Arg::Named("title", &(title))]));
                self.start_next_download();
            }
            Ok(Err(err)) => {
                self.download_rx = None;
                self.downloading = None;
                self.status = Some(err);
                self.start_next_download();
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.download_rx = None;
                self.downloading = None;
                self.start_next_download();
            }
        }
    }

    /// Registra la pista descargada sin reproducirla. Devuelve su índice en la cola.
    fn register_yt_track(&mut self, result: SearchResult, path: PathBuf) -> usize {
        let mut entry = metadata_from_path(&path).unwrap_or_else(|| LibraryEntry {
            path: path.clone(),
            title: result.title.clone(),
            artist: result.channel.clone(),
            album: String::new(),
            duration_secs: 0.0,
            cover: None,
            yt_id: None,
        });
        entry.path = path;
        entry.title = result.title;
        if !result.channel.is_empty() {
            entry.artist = result.channel;
        }
        entry.yt_id = Some(result.id);
        write_sidecar_meta(&entry.path, &entry.title, &entry.artist);
        if entry.cover.is_none() {
            let thumb = entry.path.with_extension("jpg");
            if let Ok(bytes) = std::fs::read(&thumb) {
                if !bytes.is_empty() {
                    entry.cover = Some(bytes);
                }
            }
        }

        let library_idx = match self.st.library.iter().position(|e| e.path == entry.path) {
            Some(index) => index,
            None => {
                self.st.library.push(entry);
                self.st.library.len() - 1
            }
        };

        let queue_idx = match self.st.queue.iter().position(|&i| i == library_idx) {
            Some(index) => index,
            None => {
                self.st.queue.push(library_idx);
                self.st.queue.len() - 1
            }
        };
        save_library(&self.st.library);
        queue_idx
    }

    // -- Escanear carpetas --------------------------------------------------

    /// Lee las carpetas por defecto y las vigiladas en un hilo aparte y avisa
    /// al terminar.
    fn scan_folders(&mut self) {
        let mut dirs = Self::default_folders();
        dirs.extend(self.watched_dirs());
        self.scan_paths(dirs, true, false);
    }

    /// Escanea `dirs` en un hilo aparte y añade a la biblioteca solo lo que
    /// todavía no está. `subfolders` decide si entra en las subcarpetas y
    /// `watched` marca el escaneo como de carpetas vigiladas (para el aviso).
    fn scan_paths(&mut self, dirs: Vec<PathBuf>, subfolders: bool, watched: bool) {
        if self.scan_rx.is_some() {
            return;
        }
        let dirs: Vec<PathBuf> = dirs.into_iter().filter(|dir| dir.exists()).collect();
        if dirs.is_empty() {
            return;
        }

        let known: Vec<PathBuf> = self.st.library.iter().map(|e| e.path.clone()).collect();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut files = Vec::new();
            for dir in &dirs {
                if dir.is_dir() {
                    discover_tracks_in(dir, subfolders, &mut files);
                } else {
                    files.push(dir.clone());
                }
            }
            let mut found: Vec<LibraryEntry> = Vec::new();
            for file in files {
                if known.contains(&file) || found.iter().any(|e| e.path == file) {
                    continue;
                }
                if let Some(entry) = metadata_from_path(&file) {
                    found.push(entry);
                }
            }
            let _ = tx.send(found);
            ctx.request_repaint();
        });
        self.scan_rx = Some(rx);
        self.scan_watched = watched;
    }

    /// Incorpora lo que encontró el escaneo (como mucho una vez por fotograma).
    fn poll_scan(&mut self) {
        let Some(rx) = self.scan_rx.as_ref() else {
            return;
        };
        let found = match rx.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.scan_rx = None;
                return;
            }
        };
        self.scan_rx = None;
        let watched = self.scan_watched;
        self.scan_watched = false;
        if found.is_empty() {
            return;
        }

        let added = found.len();
        self.st.library.extend(found);
        self.library_rows_cache = None;
        if self.st.queue.is_empty() && !self.st.library.is_empty() {
            self.st.queue = (0..self.st.library.len()).collect();
        }
        save_library(&self.st.library);
        self.status = Some(scan_notice(added, watched));
    }

    /// Convierte lo escrito en ruta; entiende `~/` como la carpeta personal.
    fn expand_folder_path(raw: &str) -> PathBuf {
        let raw = raw.trim();
        if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
            if let Some(home) = home_dir() {
                return home.join(rest);
            }
        }
        PathBuf::from(raw)
    }

    /// Carpetas vigiladas guardadas en los ajustes.
    fn watched_dirs(&self) -> Vec<PathBuf> {
        self.settings
            .watched_folders
            .iter()
            .map(|folder| Self::expand_folder_path(folder))
            .collect()
    }

    /// Añade una carpeta a las vigiladas y guarda los ajustes.
    fn watch_folder(&mut self, raw: &str) {
        if raw.trim().is_empty() {
            return;
        }
        let path = Self::expand_folder_path(raw);
        if !path.is_dir() {
            self.status = Some(crate::i18n::trf("La carpeta «{}» no existe.", &[crate::i18n::Arg::Pos(&(path.display()))]));
            return;
        }
        let text = path.to_string_lossy().into_owned();
        if self.settings.watched_folders.iter().any(|f| f == &text) {
            self.status = Some(String::from(crate::i18n::tr("Esa carpeta ya está vigilada.")));
            return;
        }
        self.settings.watched_folders.push(text);
        save_settings(&self.settings);
        // Se escanea ya mismo, sin esperar a la siguiente vuelta.
        self.watch_scan_at = None;
        self.status = Some(crate::i18n::trf("Carpeta vigilada: {}. Lo que aparezca se añadirá solo.", &[crate::i18n::Arg::Pos(&(path.display()))]));
    }

    /// Quita una carpeta de las vigiladas; las canciones ya añadidas quedan.
    fn unwatch_folder(&mut self, index: usize) {
        if index >= self.settings.watched_folders.len() {
            return;
        }
        let removed = self.settings.watched_folders.remove(index);
        save_settings(&self.settings);
        self.status = Some(crate::i18n::trf("«{removed}» ya no se vigila; sus canciones siguen en la biblioteca.", &[crate::i18n::Arg::Named("removed", &(removed))]));
    }

    /// Cada 30 s mira las carpetas vigiladas y añade lo que haya entrado.
    fn tick_watch_folders(&mut self) {
        if self
            .watch_scan_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            return;
        }
        if self.scan_rx.is_some() {
            return;
        }
        let dirs = self.watched_dirs();
        self.watch_scan_at = Some(Instant::now());
        if dirs.is_empty() {
            return;
        }
        self.scan_paths(dirs, self.settings.watch_subfolders, true);
    }

    // -- Importar playlist o álbum ------------------------------------------

    fn start_import(&mut self) {
        let url = self.import_input.trim().to_string();
        if url.is_empty() || self.import_rx.is_some() {
            return;
        }
        self.status = None;
        self.import_total = 0;
        self.import_done = 0;
        self.import_errors = 0;
        self.import_order = ImportOrder::default();
        self.import_cancel.store(false, Ordering::Relaxed);

        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        let cancel = self.import_cancel.clone();
        std::thread::spawn(move || {
            match yt_resolve(&url) {
                Ok(list) if list.is_empty() => {
                    let _ = tx.send(ImportMsg::Failed(String::from(
                        crate::i18n::tr("el enlace no contiene pistas reconocibles"),
                    )));
                }
                Ok(list) => {
                    let _ = tx.send(ImportMsg::Resolved(list.len()));
                    ctx.request_repaint();
                    // Hasta tres descargas a la vez; cada una reintenta una vez
                    // si falla, y los resultados se añaden en orden de la lista.
                    let worker_tx = tx.clone();
                    let worker_ctx = ctx.clone();
                    let work_cancel = cancel.clone();
                    run_parallel(
                        list,
                        IMPORT_MAX,
                        move |item: SearchResult| {
                            if import_cancelled(&work_cancel) {
                                return Err(String::from(import_cancelled_message()));
                            }
                            let id = item.id.clone();
                            let outcome = yt_fetch_retry(&id, &work_cancel)
                                .map(|path| (item, path));
                            worker_ctx.request_repaint();
                            outcome
                        },
                        move |index, result| {
                            let _ = worker_tx.send(ImportMsg::Track(index, result));
                        },
                    );
                    if !import_cancelled(&cancel) {
                        let _ = tx.send(ImportMsg::Done);
                    }
                }
                Err(err) => {
                    let _ = tx.send(ImportMsg::Failed(err));
                }
            }
            ctx.request_repaint();
        });
        self.import_rx = Some(rx);
    }

    /// Posición en la biblioteca de la pista que suena, si está en ella.
    fn current_library_index(&self) -> Option<usize> {
        let path = &self.st.current()?.path;
        library_index_of(&self.st.library, path)
    }

    /// Detiene la importación en curso. Las descargas terminadas se quedan en
    /// la carpeta de YouTube y las pistas ya añadidas siguen en la cola.
    fn cancel_import(&mut self) {
        if self.import_rx.is_none() {
            return;
        }
        self.import_cancel.store(true, Ordering::Relaxed);
        self.import_rx = None;
        self.import_total = 0;
        self.import_order = ImportOrder::default();
        let done = self.import_done.saturating_sub(self.import_errors);
        self.status = Some(if done == 0 {
            String::from(crate::i18n::tr("Importación cancelada; no se descargó ninguna pista nueva."))
        } else {
            crate::i18n::trf("Importación cancelada; se conservan las {done} {} ya descargada{}.", &[crate::i18n::Arg::Pos(&(if done == 1 { crate::i18n::tr("canción") } else { crate::i18n::tr("canciones") })), crate::i18n::Arg::Pos(&(if done == 1 { "" } else { "s" })), crate::i18n::Arg::Named("done", &(done))])
        });
    }

    /// Procesa como mucho un mensaje de importación por fotograma.
    fn poll_import(&mut self) {
        let Some(rx) = self.import_rx.as_ref() else {
            return;
        };
        let message = match rx.try_recv() {
            Ok(message) => message,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.import_rx = None;
                return;
            }
        };

        match message {
            ImportMsg::Resolved(total) => {
                self.import_total = total;
                self.import_done = 0;
                self.import_order.start(total);
            }
            ImportMsg::Track(index, result) => {
                // Las descargas terminan en cualquier orden: se guardan en su
                // posición y se añaden a la cola cuando ya toca.
                for finished in self.import_order.push(index, result) {
                    self.import_done += 1;
                    match finished {
                        Ok((result, path)) => {
                            self.register_yt_track(result, path);
                        }
                        Err(err) => {
                            self.import_errors += 1;
                            self.status = Some(err);
                        }
                    }
                }
            }
            ImportMsg::Done => {
                self.import_rx = None;
                self.import_total = 0;
                let ok = self.import_done.saturating_sub(self.import_errors);
                self.status = Some(if self.import_errors == 0 {
                    crate::i18n::trf("{ok} {} importada{} y añadida{} a la cola.", &[crate::i18n::Arg::Pos(&(if ok == 1 { crate::i18n::tr("canción") } else { crate::i18n::tr("canciones") })), crate::i18n::Arg::Pos(&(if ok == 1 { "" } else { "s" })), crate::i18n::Arg::Pos(&(if ok == 1 { "" } else { "s" })), crate::i18n::Arg::Named("ok", &(ok))])
                } else {
                    crate::i18n::trf("{ok} {} importada{} a la cola; {} no se pudo{} descargar.", &[crate::i18n::Arg::Pos(&(if ok == 1 { crate::i18n::tr("canción") } else { crate::i18n::tr("canciones") })), crate::i18n::Arg::Pos(&(if ok == 1 { "" } else { "s" })), crate::i18n::Arg::Pos(&(self.import_errors)), crate::i18n::Arg::Pos(&(if self.import_errors == 1 { "" } else { "ieron" })), crate::i18n::Arg::Named("ok", &(ok))])
                });
            }
            ImportMsg::Failed(err) => {
                self.import_rx = None;
                self.import_total = 0;
                self.status = Some(err);
            }
        }
    }

    // -- Copia de seguridad ---------------------------------------------------

    /// Ruta de la copia: lo escrito o `apolo-copia.zip` en la carpeta de datos.
    fn backup_path(raw: &str) -> PathBuf {
        if raw.trim().is_empty() {
            backup_default_path()
        } else {
            expand_tilde(raw.trim())
        }
    }

    /// Guarda el estado actual y crea el zip con los datos.
    fn export_backup(&mut self, raw: &str) {
        let path = Self::backup_path(raw);
        self.persist_queue();
        save_library(&self.st.library);
        save_playlists(&self.playlists);
        save_favorites(&self.favorites);
        save_settings(&self.settings);
        save_history(&self.st.history);
        self.st.save_stats();
        let eq = *self.eq.lock().unwrap_or_else(|e| e.into_inner());
        let normalize = self.norm.lock().unwrap_or_else(|e| e.into_inner()).enabled;
        save_audio_settings(&eq, self.crossfade_secs, normalize, &self.eq_presets);
        match export_backup_zip(&path, &data_dir()) {
            Ok(count) => {
                self.backup_input = path.to_string_lossy().into_owned();
                self.status = Some(crate::i18n::trf("Copia exportada: {count} archivos en {}", &[crate::i18n::Arg::Pos(&(path.display())), crate::i18n::Arg::Named("count", &(count))]));
            }
            Err(err) => self.status = Some(crate::i18n::trf("No se pudo exportar la copia: {err}", &[crate::i18n::Arg::Named("err", &(err))])),
        }
    }

    /// Comprueba que la copia existe y pide confirmación antes de sobrescribir.
    fn prepare_import_backup(&mut self, raw: &str) {
        let path = Self::backup_path(raw);
        if !path.is_file() {
            self.status = Some(crate::i18n::trf("No se encontró la copia: {}", &[crate::i18n::Arg::Pos(&(path.display()))]));
            return;
        }
        self.confirm = Some(Confirm {
            title: String::from(crate::i18n::tr("Importar copia de seguridad")),
            body: crate::i18n::trf("Se sustituirán la biblioteca, las playlists, la cola, los ajustes, el audio, los favoritos, las estadísticas, el historial y las letras por los de {}. ¿Continuar?", &[crate::i18n::Arg::Pos(&(path.display()))]),
            action: Action::ConfirmImportBackup(path.to_string_lossy().into_owned()),
        });
    }

    /// Importa la copia y vuelve a leer los datos de disco.
    fn import_backup(&mut self, raw: &str) {
        let path = Self::backup_path(raw);
        match import_backup_zip(&path, &data_dir()) {
            Ok(count) => {
                self.reload_from_disk();
                self.status = Some(crate::i18n::trf("Copia importada: {count} archivos. Se sustituyeron los datos anteriores.", &[crate::i18n::Arg::Named("count", &(count))]));
            }
            Err(err) => self.status = Some(crate::i18n::trf("No se pudo importar la copia: {err}", &[crate::i18n::Arg::Named("err", &(err))])),
        }
    }

    /// Vuelve a leer de disco ajustes, audio, favoritos, playlists, biblioteca,
    /// cola, estadísticas e historial, después de importar una copia.
    fn reload_from_disk(&mut self) {
        self.st.stop();
        self.settings = load_settings();
        self.refresh_image_palette();
        self.theme = apply_image_palette(
            theme_from(self.settings.kind, self.settings.accent, self.settings.density),
            self.image_palette,
            self.settings.kind,
        );
        self.ctx.set_zoom_factor(self.settings.scale);
        let (eq, crossfade, normalize, presets) = load_audio_settings();
        *self.eq.lock().unwrap_or_else(|e| e.into_inner()) = eq;
        self.crossfade_secs = crossfade;
        self.norm.lock().unwrap_or_else(|e| e.into_inner()).enabled = normalize;
        self.eq_presets = presets;
        self.st.refresh_gain();
        self.favorites = load_favorites();
        self.playlists = load_playlists();
        self.selected_playlist = None;
        self.st.library.clear();
        for line in read_lines(&library_file()) {
            let path = remap_yt_path(PathBuf::from(&line));
            if path.is_file() && !self.st.library.iter().any(|e| e.path == path) {
                if let Some(entry) = metadata_from_path(&path) {
                    self.st.library.push(entry);
                }
            }
        }
        let saved = load_queue();
        let mut restored = Vec::new();
        for path in &saved.paths {
            if let Some(index) = self.st.library.iter().position(|e| e.path == *path) {
                if !restored.contains(&index) {
                    restored.push(index);
                }
            }
        }
        if restored.is_empty() {
            self.st.queue = (0..self.st.library.len()).collect();
            self.st.queue_position = 0;
            self.st.resume_hint = None;
        } else {
            self.st.queue_position = saved.position.min(restored.len() - 1);
            self.st.queue = restored;
            let resume = if let Some(entry) = self.st.entry_at(self.st.queue_position) {
                if saved.secs > 0.5 && saved.secs + 0.25 < entry.duration_secs {
                    Some(saved.secs)
                } else {
                    None
                }
            } else {
                None
            };
            self.st.resume_hint = resume;
        }
        let stats = load_plays();
        self.st.plays = stats.counts;
        self.st.listen_secs = stats.seconds;
        self.st.history = load_history();
        self.st.cover_for = None;
        self.np_cover = None;
        self.thumbs.clear();
        self.library_rows_cache = None;
    }

    // -- Carátulas desde iTunes ----------------------------------------------

    /// Busca la carátula de una pista y la guarda junto al archivo. Si el editor
    /// de etiquetas está abierto en esa pista, usa el título y el artista
    /// escritos allí.
    fn fetch_cover(&mut self, index: usize) {
        let Some(entry) = self.st.library.get(index).cloned() else {
            return;
        };
        if entry.cover.is_some() {
            self.status = Some(String::from(crate::i18n::tr("Esta pista ya tiene carátula.")));
            return;
        }
        let (title, artist) = if self.tag_editor == Some(index) {
            let title = if self.tag_title.trim().is_empty() {
                entry.title.clone()
            } else {
                self.tag_title.clone()
            };
            let artist = if self.tag_artist.trim().is_empty() {
                entry.artist.clone()
            } else {
                self.tag_artist.clone()
            };
            (title, artist)
        } else {
            (entry.title.clone(), entry.artist.clone())
        };
        self.start_cover_search(Some((index, entry.path, title, artist)));
    }

    /// Busca carátulas en iTunes en segundo plano: una sola pista o todas las
    /// que no tienen. No sustituye las que ya existen.
    fn start_cover_search(&mut self, single: Option<(usize, PathBuf, String, String)>) {
        if self.cover_rx.is_some() {
            return;
        }
        let targets: Vec<(usize, PathBuf, String, String)> = match single {
            Some(one) => vec![one],
            None => cover_targets(&self.st.library)
                .into_iter()
                .filter_map(|index| {
                    self.st.library.get(index).map(|entry| {
                        (
                            index,
                            entry.path.clone(),
                            entry.title.clone(),
                            entry.artist.clone(),
                        )
                    })
                })
                .collect(),
        };
        if targets.is_empty() {
            self.status = Some(String::from(crate::i18n::tr("Todas las pistas ya tienen carátula.")));
            return;
        }
        let total = targets.len();
        self.cover_progress = Some((0, total));
        self.status = Some(crate::i18n::trf("Buscando carátulas 0/{total}…", &[crate::i18n::Arg::Named("total", &(total))]));
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut found = 0usize;
            let mut missing = 0usize;
            for (done, (index, path, title, artist)) in targets.into_iter().enumerate() {
                let _ = tx.send(CoverMsg::Progress(done, total));
                match fetch_itunes_cover(&title, &artist) {
                    Ok(bytes) if write_cover_sidecar(&path, &bytes) => {
                        found += 1;
                        let _ = tx.send(CoverMsg::Found { index, bytes });
                    }
                    _ => missing += 1,
                }
                ctx.request_repaint();
            }
            let _ = tx.send(CoverMsg::Progress(total, total));
            let _ = tx.send(CoverMsg::Finished { found, missing });
            ctx.request_repaint();
        });
        self.cover_rx = Some(rx);
    }

    /// Recoge los resultados de la búsqueda de carátulas.
    fn poll_covers(&mut self) {
        let Some(rx) = self.cover_rx.as_ref() else {
            return;
        };
        let mut finished = None;
        loop {
            match rx.try_recv() {
                Ok(CoverMsg::Progress(done, total)) => {
                    self.cover_progress = Some((done, total));
                    self.status = Some(crate::i18n::trf("Buscando carátulas {done}/{total}…", &[crate::i18n::Arg::Named("done", &(done)), crate::i18n::Arg::Named("total", &(total))]));
                }
                Ok(CoverMsg::Found { index, bytes }) => {
                    let Some(entry) = self.st.library.get_mut(index) else {
                        continue;
                    };
                    let path = entry.path.clone();
                    entry.cover = Some(bytes.clone());
                    self.thumbs.remove(&path);
                    self.library_rows_cache = None;
                    if self.st.current().map(|e| e.path == path).unwrap_or(false) {
                        self.st.cover_for = None;
                    }
                    if self.tag_editor == Some(index) {
                        self.tag_cover_bytes = Some(bytes);
                    }
                    save_library(&self.st.library);
                }
                Ok(CoverMsg::Finished { found, missing }) => {
                    finished = Some((found, missing));
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.cover_rx = None;
                    break;
                }
            }
        }
        if let Some((found, missing)) = finished {
            self.cover_rx = None;
            self.cover_progress = None;
            let pistas = if found == 1 { crate::i18n::tr("pista") } else { crate::i18n::tr("pistas") };
            self.status = Some(match (found, missing) {
                (0, _) => String::from(crate::i18n::tr("No se encontraron carátulas nuevas.")),
                (f, 0) => crate::i18n::trf("{f} {pistas} con carátula nueva.", &[crate::i18n::Arg::Named("f", &(f)), crate::i18n::Arg::Named("pistas", &(pistas))]),
                (f, m) => crate::i18n::trf("{f} {pistas} con carátula nueva; {m} sin resultado.", &[crate::i18n::Arg::Named("f", &(f)), crate::i18n::Arg::Named("pistas", &(pistas)), crate::i18n::Arg::Named("m", &(m))]),
            });
        }
    }

    // -- Discord -----------------------------------------------------------

    fn poll_presence_status(&mut self) {
        loop {
            let received = self
                .presence_status_rx
                .as_ref()
                .and_then(|rx| rx.try_recv().ok());
            match received {
                Some(status) => self.presence_status = status,
                None => break,
            }
        }
    }

    /// Envía a Discord la pista y el estado actuales si cambiaron.
    fn sync_presence(&mut self) {
        if self.presence.is_none() {
            return;
        }
        let key = self.st.current().map(|e| (e.path.clone(), self.st.playing));
        if key == self.presence_key {
            return;
        }
        self.presence_key = key;

        let snapshot = self
            .st
            .current()
            .map(|e| (e.title.clone(), e.artist.clone(), e.album.clone(), e.duration_secs));
        let (playing, elapsed) = (self.st.playing, self.st.elapsed());

        let cmd = match snapshot {
            None => PresenceCmd::Clear,
            Some((title, artist, album, duration_secs)) => {
                if playing {
                    PresenceCmd::Playing {
                        title,
                        artist,
                        album,
                        elapsed_secs: elapsed,
                        duration_secs,
                    }
                } else {
                    PresenceCmd::Paused {
                        title,
                        artist,
                        album,
                    }
                }
            }
        };

        if let Some(tx) = self.presence.as_ref() {
            let _ = tx.send(cmd);
        }
    }

    /// Publica en MPRIS la pista, el estado y la posición. Solo manda la
    /// instantánea completa cuando algo cambia; mientras suena, refresca la
    /// posición cada segundo.
    fn sync_mpris(&mut self) {
        let Some(mpris) = self.mpris.as_ref() else {
            return;
        };
        let track = self.st.current().map(|entry| {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            entry.path.hash(&mut hasher);
            mpris::Track {
                key: format!("{:016x}", hasher.finish()),
                title: entry.title.clone(),
                artist: entry.artist.clone(),
                album: entry.album.clone(),
                duration: entry.duration_secs,
            }
        });
        let volume = (self.st.volume.clamp(0.0, 1.0) * 100.0).round() as i32;
        let key = (
            track.as_ref().map(|t| t.key.clone()).unwrap_or_default(),
            self.st.playing,
            self.shuffle,
            self.loop_mode.code(),
            volume,
        );
        let now = Instant::now();
        if self.mpris_key.as_ref() != Some(&key) {
            self.mpris_key = Some(key);
            self.mpris_at = Some(now);
            mpris.state(mpris::Snapshot {
                track,
                playing: self.st.playing,
                position: self.st.elapsed(),
                #[cfg(unix)]
                volume: self.st.volume,
                shuffle: self.shuffle,
                loop_mode: self.loop_mode,
            });
        } else if self.st.playing
            && self
                .mpris_at
                .map(|at| at.elapsed() >= Duration::from_millis(900))
                .unwrap_or(true)
        {
            self.mpris_at = Some(now);
            mpris.position(self.st.elapsed());
        }
    }

    // -- Portada -----------------------------------------------------------

    fn load_cover(&mut self, ctx: &egui::Context) {
        let Some(entry) = self.st.current() else {
            return;
        };
        let path = entry.path.clone();
        let bytes = entry.cover.clone();
        if self.st.cover_for.as_ref() == Some(&path) {
            return;
        }

        self.st.cover = None;
        self.np_cover = None;
        self.st.cover_for = Some(path.clone());

        let Some(bytes) = bytes else {
            return;
        };
        let Ok(image) = image::load_from_memory(&bytes) else {
            return;
        };
        let (top, bottom, accent) = np_palette(&image);
        self.np_cover = Some((path, top, bottom, accent));
        // Calidad: se conserva la proporción y se redimensiona con Lanczos3
        // a una resolución alta para que la portada no quede borrosa en pantallas
        // HiDPI o al ampliarla.
        // Se recorta al cuadrado (en lugar de deformar) para que la portada no
        // salga estirada en los rectángulos cuadrados de la interfaz.
        let image = image.resize_to_fill(1024, 1024, image::imageops::FilterType::Lanczos3);
        let rgba = image.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
        self.st.cover = Some(ctx.load_texture(
            "cover",
            color_image,
            egui::TextureOptions::LINEAR,
        ));
    }

    // -- Interfaz ----------------------------------------------------------

    fn apply_style(&self, ctx: &egui::Context) {
        let dark = !self.settings.kind.is_light();
        let accent = self.theme.accent;

        // Partimos de las visuales base (claras u oscuras) para que textos,
        // botones y separadores tengan el contraste correcto en ambos temas.
        let mut style = (*ctx.style()).clone();
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };

        visuals.panel_fill = self.theme.background;
        visuals.window_fill = self.theme.card_background;
        visuals.extreme_bg_color = self.theme.background;
        visuals.override_text_color = Some(self.theme.text);
        visuals.widgets.noninteractive.fg_stroke.color = self.theme.text;
        visuals.widgets.noninteractive.bg_fill = self.theme.card_background;
        visuals.widgets.noninteractive.weak_bg_fill = self.theme.card_background;
        visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(12);
        visuals.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0_f32, self.theme.accent.gamma_multiply(0.18));
        visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(9);
        visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(9);
        visuals.widgets.active.corner_radius = egui::CornerRadius::same(9);
        visuals.widgets.inactive.weak_bg_fill = self.theme.card_background;
        visuals.widgets.inactive.bg_fill = self.theme.text_secondary.gamma_multiply(0.32);
        visuals.widgets.hovered.weak_bg_fill = accent.gamma_multiply(0.30);
        visuals.widgets.active.weak_bg_fill = accent.gamma_multiply(0.45);
        visuals.widgets.hovered.bg_fill = accent.gamma_multiply(0.30);
        visuals.widgets.active.bg_fill = accent.gamma_multiply(0.45);
        visuals.selection.bg_fill = accent.gamma_multiply(0.40);
        visuals.hyperlink_color = accent;
        visuals.slider_trailing_fill = true;

        style.visuals = visuals;
        style.spacing.item_spacing = Vec2::new(self.theme.spacing, self.theme.spacing * 0.6);
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.animation_time = if self.settings.reduce_motion {
            0.0
        } else {
            egui::Style::default().animation_time
        };

        ctx.set_style(style);
    }
}

impl eframe::App for App {
    /// Evita que se vean franjas negras en los bordes entre paneles.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = self.theme.background;
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.st.poll_decode();
        self.apply_style(ctx);
        self.ensure_background(ctx);
        self.load_cover(ctx);
        self.poll_search();
        self.poll_yt_update();
        self.poll_download();
        self.poll_scan();
        self.tick_watch_folders();
        self.poll_import();
        self.poll_covers();
        self.poll_presence_status();
        self.poll_repair();
        self.poll_lyrics();
        if self.now_playing {
            self.ensure_np_lyrics();
        }
        self.sync_presence();
        self.sync_mpris();

        self.handle_shortcuts(ctx);
        if let Some(at) = self.sleep_at {
            let now = Instant::now();
            if now >= at {
                self.sleep_at = None;
                self.st.set_sleep_fade(0.0);
                if self.st.playing {
                    self.st.stop();
                }
                self.status = Some(String::from(crate::i18n::tr("Temporizador: reproducción detenida.")));
            } else {
                // En los últimos segundos el volumen baja poco a poco hasta cero.
                let left = (at - now).as_secs_f32();
                let fade = if left < SLEEP_FADE_SECS {
                    1.0 - (left / SLEEP_FADE_SECS).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.st.set_sleep_fade(fade);
            }
        }
        self.track_window(ctx);
        self.st.tick_fade();
        // Tiempo escuchado: se acumula al segundo y se guarda cada 15 s.
        self.st
            .add_listen(ctx.input(|i| i.stable_dt).min(1.0) as f64);
        if self.st.playing
            && self
                .stats_saved_at
                .map(|at| at.elapsed() > Duration::from_secs(15))
                .unwrap_or(true)
        {
            self.st.save_stats();
            self.stats_saved_at = Some(Instant::now());
        }
        // Al final de una pista: fundido cruzado, repetir, aleatorio o parar.
        self.maybe_crossfade();
        self.handle_track_end();
        self.persist_queue();

        let sleep_fading = self
            .sleep_at
            .map(|at| at.saturating_duration_since(Instant::now()).as_secs_f32() <= SLEEP_FADE_SECS)
            .unwrap_or(false);
        if self.st.fade.is_some() || sleep_fading {
            ctx.request_repaint_after(Duration::from_millis(40));
        } else if self.st.playing
            || self.searching()
            || self.downloading.is_some()
            || !self.download_queue.is_empty()
            || self.st.play_rx.is_some()
            || self.import_rx.is_some()
            || self.cover_rx.is_some()
            || self.scan_rx.is_some()
            || self.repair_rx.is_some()
            || self.sleep_at.is_some()
            || (self.lyrics_window && self.lyrics.is_synced())
        {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        let mut actions = self.poll_media_keys();
        let mut show_window = false;
        if let Some(tray) = self.tray.as_ref() {
            tray.poll(&mut actions, &mut show_window);
            if self.tray_playing != Some(self.st.playing) {
                tray.set_playing(self.st.playing);
                self.tray_playing = Some(self.st.playing);
            }
        }
        if show_window {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        actions.extend(self.ui_shell(ctx));
        for action in actions {
            self.apply(action);
        }
        // Todo aviso que llega a la interfaz queda también en `errores.log`.
        if self.status != self.logged_status {
            if let Some(message) = self.status.as_deref() {
                logfile::write(message);
            }
            self.logged_status = self.status.clone();
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.queue_drag = None;
        }
    }
}

/// Logo de la interfaz (la misma imagen que el icono), como textura de egui.
fn load_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../assets/apolo-logo.png");
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.resize_to_fill(128, 128, image::imageops::FilterType::Lanczos3);
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    if size[0] == 0 || size[1] == 0 {
        return None;
    }
    Some(ctx.load_texture(
        "apolo-logo",
        egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
        egui::TextureOptions::LINEAR,
    ))
}

/// Icono de la ventana, incrustado en el binario.
fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/apolo-logo.png");
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.resize_to_fill(256, 256, image::imageops::FilterType::Lanczos3);
    let rgba = image.to_rgba8();
    Some(egui::IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

fn fmt_time(secs: f64) -> String {
    let secs = secs.max(0.0) as u64;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

// ---------------------------------------------------------------------------
// Decodificación con symphonia
// ---------------------------------------------------------------------------

/// Fuente de rodio que decodifica la pista en streaming (paquete a paquete),
/// así la reproducción empieza casi al instante en vez de esperar a decodificar
/// el archivo entero.
struct SymphoniaSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    file_channels: usize,
    sample_rate: u32,
    buf: Vec<f32>,
    pos: usize,
    /// Muestras estéreo que hay que descartar al arrancar tras un seek.
    skip: usize,
    total_frames: Option<u64>,
}

impl SymphoniaSource {
    fn open(path: &Path, skip_secs: f64) -> Option<Self> {
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let file = std::fs::File::open(path).ok()?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut probed = get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .ok()?;

        let track = select_audio_track(&*probed.format)?;
        let decoder = get_codecs()
            .make(&track.codec_params, &Default::default())
            .ok()?;

        // Salta en el contenedor hasta cerca del punto pedido.
        let mut start_secs = 0.0_f64;
        if skip_secs > 0.05 {
            let time = Time::new(skip_secs as u64, skip_secs.fract());
            if let Ok(seeked) = probed.format.seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(track.id),
                },
            ) {
                if let Some(time_base) = track.codec_params.time_base {
                    let actual = time_base.calc_time(seeked.actual_ts);
                    start_secs = actual.seconds as f64 + actual.frac;
                }
            }
        }

        let sample_rate = track.codec_params.sample_rate.unwrap_or(44_100);
        let file_channels = track
            .codec_params
            .channels
            .map(|c| c.count())
            .unwrap_or(2)
            .max(1);
        let total_frames = track.codec_params.n_frames;
        let remaining = (skip_secs - start_secs).max(0.0);
        let skip = ((remaining * sample_rate as f64) as usize).saturating_mul(2);

        Some(Self {
            format: probed.format,
            decoder,
            track_id: track.id,
            file_channels,
            sample_rate,
            buf: Vec::new(),
            pos: 0,
            skip,
            total_frames,
        })
    }

    /// Decodifica el siguiente paquete de audio a estéreo en `buf`.
    /// Devuelve `false` cuando ya no queda audio.
    fn fill(&mut self) -> bool {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(_) => return false,
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(_) => return false,
            };
            let spec = *decoded.spec();
            let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            buffer.copy_interleaved_ref(decoded);

            self.buf.clear();
            self.pos = 0;
            if self.file_channels == 1 {
                for &sample in buffer.samples() {
                    self.buf.push(sample);
                    self.buf.push(sample);
                }
            } else {
                for frame in buffer.samples().chunks_exact(self.file_channels) {
                    self.buf.push(frame[0]);
                    self.buf.push(frame[1]);
                }
            }

            if self.skip > 0 {
                let drop = self.skip.min(self.buf.len());
                self.buf.drain(..drop);
                self.skip -= drop;
            }
            if !self.buf.is_empty() {
                return true;
            }
        }
    }
}

impl Iterator for SymphoniaSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buf.len() && !self.fill() {
            return None;
        }
        let sample = self.buf[self.pos];
        self.pos += 1;
        Some(sample)
    }
}

impl rodio::Source for SymphoniaSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.total_frames
            .map(|frames| Duration::from_secs_f64(frames as f64 / self.sample_rate.max(1) as f64))
    }
}

// ---------------------------------------------------------------------------
// Ecualizador (filtros biquad en cascada)
// ---------------------------------------------------------------------------

/// Filtro biquad con estado interno (uno por canal y banda).
#[derive(Clone, Copy, Debug)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    /// Filtro de campana ("peaking") con `q` de ancho y ganancia en dB.
    fn peaking(sample_rate: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || sample_rate <= 0.0 {
            return Self::identity();
        }
        let nyquist = sample_rate * 0.5;
        let freq = freq.min(nyquist * 0.9).max(20.0);
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / sample_rate;
        let alpha = w0.sin() / (2.0 * q);
        let cos = w0.cos();
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos) / a0,
            a2: (1.0 - alpha / a) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Fuente de rodio que aplica el ecualizador sin redecodificar la pista.
struct EqSource<S> {
    inner: S,
    filters: [[Biquad; 10]; 2],
    channel: usize,
    sample_rate: u32,
    shared: Arc<Mutex<EqSettings>>,
    applied: EqSettings,
    norm: Arc<Mutex<NormState>>,
    applied_norm: NormState,
    counter: u32,
}

impl<S: rodio::Source<Item = f32>> EqSource<S> {
    fn new(
        inner: S,
        sample_rate: u32,
        shared: Arc<Mutex<EqSettings>>,
        norm: Arc<Mutex<NormState>>,
    ) -> Self {
        let applied = *shared.lock().unwrap_or_else(|error| error.into_inner());
        let applied_norm = *norm.lock().unwrap_or_else(|error| error.into_inner());
        let mut source = Self {
            inner,
            filters: [[Biquad::identity(); 10]; 2],
            channel: 0,
            sample_rate,
            shared,
            applied,
            norm,
            applied_norm,
            counter: 0,
        };
        source.rebuild(applied);
        source
    }

    /// Recalcula los coeficientes; el estado de los filtros se conserva.
    fn rebuild(&mut self, settings: EqSettings) {
        let rate = self.sample_rate as f32;
        for (index, freq) in EQ_BANDS.iter().enumerate() {
            let gain = if settings.enabled {
                settings.gains[index]
            } else {
                0.0
            };
            for channel in 0..2 {
                let old = self.filters[channel][index];
                let mut filter = Biquad::peaking(rate, *freq, 1.1, gain);
                filter.x1 = old.x1;
                filter.x2 = old.x2;
                filter.y1 = old.y1;
                filter.y2 = old.y2;
                self.filters[channel][index] = filter;
            }
        }
        self.applied = settings;
    }
}

impl<S: rodio::Source<Item = f32>> Iterator for EqSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.inner.next()?;
        self.counter = self.counter.wrapping_add(1);
        if self.counter % 512 == 0 {
            let latest = self
                .shared
                .try_lock()
                .map(|settings| *settings)
                .unwrap_or(self.applied);
            if latest != self.applied {
                self.rebuild(latest);
            }
            self.applied_norm = self
                .norm
                .try_lock()
                .map(|norm| *norm)
                .unwrap_or(self.applied_norm);
        }
        let channel = self.channel;
        self.channel ^= 1;
        let gain = if self.applied_norm.enabled {
            self.applied_norm.gain
        } else {
            1.0
        };
        if !self.applied.enabled && gain == 1.0 {
            return Some(sample);
        }
        let mut value = sample * gain;
        if self.applied.enabled {
            for filter in self.filters[channel].iter_mut() {
                value = filter.process(value);
            }
        }
        Some(value.clamp(-1.0, 1.0))
    }
}

impl<S: rodio::Source<Item = f32>> rodio::Source for EqSource<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

fn select_audio_track(reader: &dyn FormatReader) -> Option<Track> {
    if let Some(track) = reader.default_track() {
        return Some(track.clone());
    }
    reader
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)
        .cloned()
}

/// Decodifica `path` entera a muestras estéreo `f32` (solo para `--check`).
fn decode_stereo(path: &Path, skip_secs: f64) -> Option<(Vec<f32>, u32)> {
    let source = SymphoniaSource::open(path, skip_secs)?;
    let sample_rate = source.sample_rate;
    let samples: Vec<f32> = source.collect();
    if samples.is_empty() {
        None
    } else {
        Some((samples, sample_rate))
    }
}

// ---------------------------------------------------------------------------
// Arranque
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Autocomprobación sin interfaz (`cargo run -- --check`)
// ---------------------------------------------------------------------------

/// Espera a que la pista pedida termine de decodificarse y empiece a sonar.
fn wait_until_playing(st: &mut PlayerState, timeout: Duration) -> Result<(), String> {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        st.poll_decode();
        if st.play_rx.is_none() {
            return if st.sink.is_some() {
                Ok(())
            } else {
                Err(String::from("la pista no llegó a sonar"))
            };
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(String::from("la decodificación tardó demasiado"))
}

fn wait_until_finished(st: &mut PlayerState, timeout: Duration) -> Result<Duration, String> {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        st.poll_decode();
        if st.play_rx.is_some() {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        match st.sink.as_ref() {
            Some(sink) if !sink.empty() => {}
            _ => return Ok(start.elapsed()),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(format!(
        "la pista no terminó en {:.0}s",
        timeout.as_secs_f64()
    ))
}

fn run_check() -> Result<(), String> {
    let music = Path::new("music");
    if !music.is_dir() {
        return Err(format!("no existe la carpeta «{}»", music.display()));
    }

    let mut st = PlayerState::default();
    match OutputStream::try_default() {
        Ok(output) => st.output = Some(output),
        Err(err) => println!("AVISO: sin dispositivo de audio ({err}); se omite la prueba de reproducción"),
    }

    // 1. Carga de la biblioteca.
    st.add_path(music);
    if st.library.len() < 2 {
        return Err(format!(
            "se esperaban al menos 2 pistas, se cargaron {}",
            st.library.len()
        ));
    }
    if st.queue.len() != st.library.len() {
        return Err(format!(
            "la cola ({} pistas) no coincide con la biblioteca ({} pistas)",
            st.queue.len(),
            st.library.len()
        ));
    }
    println!("OK carga: {} pistas en la cola", st.queue.len());

    // 2. Decodificación y seek de cada pista.
    for entry in st.library.clone() {
        let name = entry
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if (entry.duration_secs - entry.duration_secs.round()).abs() > 0.05 {
            return Err(format!(
                "duración sospechosa para {name}: {:.3}s",
                entry.duration_secs
            ));
        }

        let (samples, rate) = decode_stereo(&entry.path, 0.0)
            .ok_or_else(|| format!("no se pudo decodificar {name}"))?;
        if samples.is_empty() {
            return Err(format!("{name} decodificó 0 muestras"));
        }
        let secs = samples.len() as f64 / (rate as f64 * 2.0);
        if (secs - entry.duration_secs).abs() > 0.1 {
            return Err(format!(
                "{name}: decodificados {secs:.3}s pero los metadatos dicen {:.3}s",
                entry.duration_secs
            ));
        }
        println!("OK decodificación: {name} → {secs:.2}s a {rate} Hz, {} muestras estéreo", samples.len());

        let skip = ((0.25 * rate as f64) as usize) * 2;
        let (seeked, seek_rate) = decode_stereo(&entry.path, 0.25)
            .ok_or_else(|| format!("el seek de {name} no devolvió audio"))?;
        if seek_rate != rate {
            return Err(format!("{name}: el seek cambió la frecuencia de muestreo"));
        }
        if seeked.len() != samples.len() - skip {
            return Err(format!(
                "{name}: tras el seek hay {} muestras, se esperaban {}",
                seeked.len(),
                samples.len() - skip
            ));
        }
        if seeked[..64] != samples[skip..skip + 64] {
            return Err(format!("{name}: el audio tras el seek no está desplazado a 0,25 s"));
        }
        println!(
            "OK seek: {name} desde 0,25s → {:.2}s restantes",
            seeked.len() as f64 / (rate as f64 * 2.0)
        );
    }

    // 3. Reproducción real y salto automático de pista.
    if st.output.is_none() {
        println!("OMITIDO: reproducción y salto automático (sin salida de audio)");
        return Ok(());
    }

    // Buscar más allá del final no debe dejar el reproductor parado.
    if !st.start_track(0, 0.0) {
        return Err(String::from("no se pudo iniciar la reproducción de la pista 1"));
    }
    wait_until_playing(&mut st, Duration::from_secs(5))?;
    st.seek(999.0);
    wait_until_playing(&mut st, Duration::from_secs(5))?;
    if !st.playing || st.sink.as_ref().map(|s| s.empty()).unwrap_or(true) {
        return Err(String::from(
            "buscar más allá del final detuvo la reproducción",
        ));
    }
    println!("OK seek al límite: sigue reproduciendo");
    st.stop();

    if !st.start_track(0, 0.0) {
        return Err(String::from("no se pudo iniciar la reproducción de la pista 1"));
    }
    let first = wait_until_finished(&mut st, Duration::from_secs(20))?;
    println!("OK reproducción: pista 1 sonó {:.2}s", first.as_secs_f64());

    if !st.advance_if_finished() {
        return Err(String::from("no se produjo el salto automático de pista"));
    }
    if st.queue_position != 1 {
        return Err(format!(
            "tras el salto automático la posición es {} y se esperaba 1",
            st.queue_position
        ));
    }
    println!("OK salto automático: ahora suena la pista 2");

    let second = wait_until_finished(&mut st, Duration::from_secs(20))?;
    println!("OK reproducción: pista 2 sonó {:.2}s", second.as_secs_f64());

    st.stop();

    // Fundido cruzado: la pista 2 entra mientras la 1 se apaga.
    if !st.start_track(0, 0.0) {
        return Err(String::from("no se pudo iniciar la pista 1 para el fundido"));
    }
    wait_until_playing(&mut st, Duration::from_secs(5))?;
    if !st.start_crossfade(1, 0.6) {
        return Err(String::from("no se pudo iniciar el fundido cruzado"));
    }
    if st.queue_position != 1 || st.fade.is_none() {
        return Err(String::from("el fundido cruzado no cambió de pista"));
    }
    std::thread::sleep(Duration::from_millis(800));
    st.tick_fade();
    if st.fade.is_some() {
        return Err(String::from("el fundido cruzado no terminó a tiempo"));
    }
    println!("OK fundido cruzado: mezcla de 0,6 s y cambio a la pista 2");

    st.stop();

    // Temporizador de apagado: el volumen baja antes de detener la música.
    if !st.start_track(0, 0.0) {
        return Err(String::from("no se pudo iniciar la pista 1 para el temporizador"));
    }
    wait_until_playing(&mut st, Duration::from_secs(5))?;
    let saved_volume = st.volume;
    st.set_volume(1.0);
    st.set_sleep_fade(0.5);
    let half = st.sink.as_ref().map(|s| s.volume()).unwrap_or(-1.0);
    st.set_sleep_fade(1.0);
    let silent = st.sink.as_ref().map(|s| s.volume()).unwrap_or(-1.0);
    st.stop();
    st.set_volume(saved_volume);
    if (half - 0.5).abs() > 0.01 || silent > 0.01 {
        return Err(format!(
            "el fundido del temporizador dejó el volumen en {half:.2} y luego {silent:.2}; se esperaba 0,50 y 0,00"
        ));
    }
    if st.sleep_fade != 0.0 {
        return Err(String::from("el fundido del temporizador no se reinició al parar"));
    }
    println!("OK temporizador: el volumen baja 1,00 → 0,50 → 0,00 y vuelve al normal al parar");

    // 3b. yt-dlp: resolución del binario y detección de errores de versión vieja.
    yt::migrate();
    if yt::managed_path().starts_with(data_dir()) {
        println!(
            "OK yt-dlp: la copia gestionada vive en la carpeta de datos ({})",
            yt::managed_path().display()
        );
    } else {
        #[cfg(not(windows))]
        return Err(String::from(
            "la copia gestionada de yt-dlp debería estar en la carpeta de datos",
        ));
    }
    match yt::version() {
        Some(version) => {
            let source = match yt::source() {
                yt::Source::Managed => "copia gestionada",
                yt::Source::System => "sistema",
                yt::Source::Missing => "sin binario",
            };
            println!("OK yt-dlp: {version} ({source})");
        }
        None => println!("OMITIDO: yt-dlp (no instalado; la app puede descargarlo)"),
    }
    {
        if !yt::looks_outdated("ERROR: Sign in to confirm you’re not a bot") {
            return Err(String::from(
                "la detección de yt-dlp viejo no reconoce «Sign in to confirm»",
            ));
        }
        if yt::looks_outdated("ERROR: algo que no tiene que ver") {
            return Err(String::from(
                "la detección de yt-dlp viejo da falsos positivos",
            ));
        }
        println!("OK yt-dlp: errores de versión vieja detectados");
    }

    // 3c. Descargas en paralelo: tope de hilos y todos los resultados.
    {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = std::sync::mpsc::channel::<(usize, u32)>();
        let (work_active, work_peak) = (active.clone(), peak.clone());
        run_parallel(
            (0..10_u32).collect::<Vec<_>>(),
            IMPORT_MAX,
            move |n| {
                let now = work_active.fetch_add(1, Ordering::SeqCst) + 1;
                work_peak.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(120));
                work_active.fetch_sub(1, Ordering::SeqCst);
                n * 2
            },
            move |index, value| {
                let _ = tx.send((index, value));
            },
        );
        let mut got: Vec<(usize, u32)> = rx.try_iter().collect();
        got.sort_by_key(|(index, _)| *index);
        let all_good = got.len() == 10
            && got
                .iter()
                .enumerate()
                .all(|(i, (index, value))| *index == i && *value == i as u32 * 2);
        if !all_good {
            return Err(String::from(
                "las descargas en paralelo perdieron o mezclaron resultados",
            ));
        }
        let peak = peak.load(Ordering::SeqCst);
        if peak > IMPORT_MAX || peak < 2 {
            return Err(format!(
                "las descargas en paralelo usaron {peak} hilos a la vez; se esperaba entre 2 y {IMPORT_MAX}"
            ));
        }
        println!(
            "OK descargas en paralelo: {peak} a la vez como máximo (tope {IMPORT_MAX}) y 10 de 10 resultados en su sitio"
        );

        // Orden de importación: llegan desordenadas (y con un error en medio)
        // y se entregan en orden de lista, sin perder las posteriores.
        let ok_result = |n: u32| -> Result<(SearchResult, PathBuf), String> {
            Ok((
                SearchResult {
                    id: format!("id{n}"),
                    title: format!("pista {n}"),
                    channel: String::new(),
                    duration_secs: 1.0,
                },
                PathBuf::from(format!("/tmp/pista-{n}.m4a")),
            ))
        };
        let ids_of = |ready: &[Result<(SearchResult, PathBuf), String>]| -> Vec<String> {
            ready
                .iter()
                .map(|item| match item {
                    Ok((result, _)) => result.id.clone(),
                    Err(err) => err.clone(),
                })
                .collect()
        };
        let mut order = ImportOrder::default();
        order.start(5);
        if !order.push(3, ok_result(3)).is_empty()
            || !order.push(2, Err(String::from("error"))).is_empty()
        {
            return Err(String::from(
                "el orden de importación adelantó pistas que tenían huecos delante",
            ));
        }
        let first = ids_of(&order.push(0, ok_result(0)));
        if first != ["id0"] {
            return Err(format!(
                "el orden de importación entregó {first:?} al llegar la pista 0"
            ));
        }
        let second = ids_of(&order.push(1, ok_result(1)));
        if second != ["id1", "error", "id3"] {
            return Err(format!(
                "el orden de importación entregó {second:?} y se esperaba id1, el error y id3"
            ));
        }
        let third = ids_of(&order.push(4, ok_result(4)));
        if third != ["id4"] {
            return Err(format!(
                "el orden de importación perdió la última pista: {third:?}"
            ));
        }
        println!(
            "OK orden de importación: 5 pistas desordenadas con un error en medio se añaden como id0, id1, error, id3, id4"
        );
    }

    // 4. YouTube (solo búsqueda; descargar tarda y gasta red).
    if yt_dlp_available() {
        let results = yt_search("daft punk")?;
        if results.is_empty() {
            return Err(String::from("la búsqueda en YouTube no devolvió resultados"));
        }
        println!(
            "OK búsqueda en YouTube: {} resultados (primero: «{}» de «{}», {:.0}s)",
            results.len(),
            results[0].title,
            results[0].channel,
            results[0].duration_secs
        );
        // Descarga (o reutiliza de caché) la primera pista y la decodifica.
        let started = std::time::Instant::now();
        let cached = yt_fetch(&results[0].id)?;
        let (samples, rate) = decode_stereo(&cached, 0.0).ok_or_else(|| {
            format!(
                "no se pudo decodificar la pista descargada ({})",
                cached.display()
            )
        })?;
        println!(
            "OK YouTube: {} → {:.1}s a {rate} Hz, decodificada en {:.1}s",
            cached
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
            samples.len() as f64 / (rate as f64 * 2.0),
            started.elapsed().as_secs_f64()
        );
    } else {
        println!("OMITIDO: YouTube (yt-dlp no instalado)");
    }

    // 5. Playlists: guardar y volver a leer el mismo contenido.
    let test_file = std::env::temp_dir().join("music-player-check-playlists.txt");
    let sample = vec![
        Playlist {
            name: String::from("Prueba"),
            paths: vec![PathBuf::from("/tmp/a.mp3"), PathBuf::from("/tmp/b.mp3")],
        },
        Playlist {
            name: String::from("Otra"),
            paths: vec![PathBuf::from("/tmp/c.mp3")],
        },
    ];
    save_playlists_at(&test_file, &sample);
    let loaded = load_playlists_at(&test_file);
    let _ = std::fs::remove_file(&test_file);
    if loaded.len() != 2
        || loaded[0].name != "Prueba"
        || loaded[0].paths.len() != 2
        || loaded[1].name != "Otra"
        || loaded[1].paths.len() != 1
    {
        return Err(String::from(
            "las playlists no se guardan y recuperan correctamente",
        ));
    }
    println!("OK playlists: 2 playlists y 3 pistas guardadas y recuperadas");

    // 5b. Cola: guardar posición, punto de escucha y pausa; volver a leerlos.
    let queue_test = std::env::temp_dir().join("music-player-check-queue.txt");
    let queue_paths = vec![PathBuf::from("/tmp/x.mp3"), PathBuf::from("/tmp/y.mp3")];
    let queue_sample = SavedQueue {
        paths: queue_paths.clone(),
        position: 1,
        secs: 42.5,
        paused: true,
    };
    save_queue_at(&queue_test, &queue_sample);
    let loaded_queue = load_queue_at(&queue_test);
    // Un archivo del formato antiguo (solo `pos=` y rutas) sigue funcionando.
    let legacy_test = std::env::temp_dir().join("music-player-check-queue-old.txt");
    write_lines(
        &legacy_test,
        &[
            String::from("pos=1"),
            String::from("/tmp/x.mp3"),
            String::from("/tmp/y.mp3"),
        ],
    );
    let legacy_queue = load_queue_at(&legacy_test);
    let _ = std::fs::remove_file(&queue_test);
    let _ = std::fs::remove_file(&legacy_test);
    if loaded_queue.paths != queue_paths
        || loaded_queue.position != 1
        || (loaded_queue.secs - 42.5).abs() > 0.01
        || !loaded_queue.paused
    {
        return Err(String::from(
            "la cola no se guarda y recupera correctamente",
        ));
    }
    if legacy_queue.paths != queue_paths
        || legacy_queue.position != 1
        || legacy_queue.secs != 0.0
        || !legacy_queue.paused
    {
        return Err(String::from("la cola del formato antiguo no se lee bien"));
    }
    println!("OK cola: 2 pistas, posición 1 y segundo 42.5 guardados y recuperados");

    // 5b2. «Reproducir a continuación», «Añadir al final» y «fijar la siguiente».
    let mut qst = PlayerState::default();
    qst.queue = vec![0, 1, 2, 3];
    qst.queue_position = 1;
    if !qst.queue_play_next(3) || qst.queue != vec![0, 1, 3, 2] || qst.queue_position != 1 {
        return Err(String::from(
            "«Reproducir a continuación» no pone la pista justo detrás de la que suena",
        ));
    }
    if !qst.queue_play_next(0)
        || qst.queue != vec![1, 0, 3, 2]
        || qst.queue[1] != 0
        || qst.queue[qst.queue_position] != 1
    {
        return Err(String::from(
            "«Reproducir a continuación» no mueve una pista que ya estaba en la cola sin cambiar la que suena",
        ));
    }
    if qst.queue_play_next(1) {
        return Err(String::from(
            "«Reproducir a continuación» no debe mover la pista que ya suena",
        ));
    }
    if !qst.queue_add_last(9) || qst.queue != vec![1, 0, 3, 2, 9] {
        return Err(String::from(
            "«Añadir al final» no añade la pista al final de la cola",
        ));
    }
    if qst.queue_add_last(9) || qst.queue != vec![1, 0, 3, 2, 9] {
        return Err(String::from(
            "«Añadir al final» no debe repetir una pista que ya está en la cola",
        ));
    }
    qst.queue_position = 1;
    if !qst.queue_pin_next(4) || qst.queue != vec![1, 0, 9, 3, 2] {
        return Err(String::from(
            "«Fijar la siguiente» no mueve la pista detrás de la que suena",
        ));
    }
    if !qst.queue_pin_next(0) || qst.queue != vec![0, 1, 9, 3, 2] || qst.queue[qst.queue_position] != 0 {
        return Err(String::from(
            "«Fijar la siguiente» no mueve una pista que estaba antes de la actual sin cambiar la que suena",
        ));
    }
    if qst.queue_pin_next(1) || qst.queue != vec![0, 1, 9, 3, 2] {
        return Err(String::from(
            "«Fijar la siguiente» no debe cambiar una pista que ya es la siguiente",
        ));
    }
    if qst.queue_pin_next(0) {
        return Err(String::from(
            "«Fijar la siguiente» no debe mover la pista que ya suena",
        ));
    }
    println!("OK reproducir a continuación: la pista queda detrás de la actual; al final, última; fijar la siguiente la mueve");

    // 5b3. Cancelar importación: no empieza pistas nuevas y conserva las hechas.
    {
        use std::sync::atomic::AtomicUsize;
        let cancel = Arc::new(AtomicBool::new(false));
        cancel.store(true, Ordering::Relaxed);
        let attempts = Arc::new(AtomicUsize::new(0));
        let flag = cancel.clone();
        let count = attempts.clone();
        run_parallel(
            (0..10_u32).collect::<Vec<_>>(),
            IMPORT_MAX,
            move |n| {
                if import_cancelled(&flag) {
                    return Err(String::from(import_cancelled_message()));
                }
                count.fetch_add(1, Ordering::SeqCst);
                Ok(n)
            },
            |_index, _result| {},
        );
        // Con la señal puesta antes de empezar, no se descarga ninguna pista.
        let started_before = attempts.load(Ordering::SeqCst);
        if started_before != 0 {
            return Err(format!(
                "la importación cancelada descargó {started_before} pistas nuevas"
            ));
        }
        // Si se cancela a mitad, las ya descargadas se conservan y las demás no empiezan.
        let cancel = Arc::new(AtomicBool::new(false));
        let downloaded = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = std::sync::mpsc::channel::<Result<u32, String>>();
        let flag = cancel.clone();
        let done_count = downloaded.clone();
        run_parallel(
            (0..8_u32).collect::<Vec<_>>(),
            1,
            move |n| {
                if import_cancelled(&flag) {
                    return Err(String::from(import_cancelled_message()));
                }
                let seen = done_count.fetch_add(1, Ordering::SeqCst) + 1;
                if seen == 2 {
                    flag.store(true, Ordering::Relaxed);
                }
                Ok(n)
            },
            move |_index, result| {
                let _ = tx.send(result);
            },
        );
        let results: Vec<Result<u32, String>> = rx.try_iter().collect();
        let kept = results.iter().filter(|r| r.is_ok()).count();
        let skipped = results
            .iter()
            .filter(|r| matches!(r, Err(e) if e == import_cancelled_message()))
            .count();
        if downloaded.load(Ordering::SeqCst) != 2 || kept != 2 || skipped != 6 {
            return Err(format!(
                "al cancelar a mitad se esperaban 2 descargadas y 6 saltadas; hubo {kept} y {skipped}"
            ));
        }
        println!("OK cancelar importación: no empieza pistas nuevas y conserva las ya descargadas");
    }

    // 5c. Ecualizador y fundido: ajustes guardados y filtro que realza.
    let audio_test = std::env::temp_dir().join("music-player-check-audio.txt");
    let eq_sample = EqSettings {
        enabled: true,
        gains: [3.0, -2.0, 1.0, 0.0, 1.5, 2.5, -1.0, 4.0, 0.5, -3.0],
    };
    let mut presets_sample = Vec::new();
    if !upsert_eq_preset(&mut presets_sample, "Mi sala", eq_sample.gains)
        || upsert_eq_preset(&mut presets_sample, "   ", eq_sample.gains)
        || presets_sample.len() != 1
    {
        return Err(String::from(
            "el preajuste propio no se guarda o acepta un nombre vacío",
        ));
    }
    // Guardar con el mismo nombre sustituye; borrar lo quita.
    upsert_eq_preset(&mut presets_sample, "Mi sala", [1.0; 10]);
    let mut presets_edit = presets_sample.clone();
    if presets_sample.len() != 1
        || presets_sample[0].gains != [1.0; 10]
        || !remove_eq_preset(&mut presets_edit, 0)
        || remove_eq_preset(&mut presets_edit, 0)
        || presets_edit.len() != 0
    {
        return Err(String::from(
            "guardar o borrar un preajuste propio no funciona",
        ));
    }
    upsert_eq_preset(&mut presets_sample, "Mi sala", eq_sample.gains);
    save_audio_settings_at(&audio_test, &eq_sample, 5.0, true, &presets_sample);
    let (eq_loaded, crossfade_loaded, normalize_loaded, presets_loaded) =
        load_audio_settings_at(&audio_test);
    let _ = std::fs::remove_file(&audio_test);
    if eq_loaded != eq_sample
        || (crossfade_loaded - 5.0).abs() > 0.01
        || !normalize_loaded
        || presets_loaded != presets_sample
    {
        return Err(String::from(
            "los ajustes de audio no se guardan y recuperan correctamente",
        ));
    }
    println!("OK audio: ecualizador de 10 bandas, fundido de 5 s, normalización y preajuste propio guardados y recuperados");
    // Un archivo antiguo de 5 bandas se convierte al de 10 al abrir.
    {
        let legacy = std::env::temp_dir().join("music-player-check-audio-old.txt");
        write_lines(
            &legacy,
            &[
                String::from("eq=on"),
                String::from("band0=6.00"),
                String::from("band1=0.00"),
                String::from("band2=-4.00"),
                String::from("band3=2.00"),
                String::from("band4=4.00"),
            ],
        );
        let (old_eq, _, _, old_presets) = load_audio_settings_at(&legacy);
        let _ = std::fs::remove_file(&legacy);
        if !old_eq.enabled
            || old_presets.len() != 0
            || (old_eq.gains[0] - 6.0).abs() > 0.01
            || (old_eq.gains[9] - 4.0).abs() > 0.01
            || (old_eq.gains[4] - (-4.0 * (500.0_f32.ln() - 230.0_f32.ln()) / (910.0_f32.ln() - 230.0_f32.ln()))).abs() > 0.01
        {
            return Err(String::from(
                "un audio.txt de 5 bandas no se convierte bien al ecualizador de 10",
            ));
        }
        println!("OK ecualizador: un audio.txt de 5 bandas se convierte al de 10");
    }

    // 5c-bis. Letras sincronizadas: lectura de un LRC con tiempos.
    {
        let lrc = "[ar:Prueba]\n[00:12.50]Primera línea\n[01:05,25]Segunda línea\n";
        let parsed = lyrics::parse(lrc);
        if !parsed.is_synced() || parsed.lines.len() != 2 {
            return Err(String::from(
                "el archivo LRC de prueba no da dos líneas sincronizadas",
            ));
        }
        if (parsed.lines[0].at - 12.5).abs() > 0.01 || (parsed.lines[1].at - 65.25).abs() > 0.01 {
            return Err(String::from("los tiempos del LRC no se leen bien"));
        }
        if parsed.index_at(15.0) != Some(0) || parsed.index_at(70.0) != Some(1) {
            return Err(String::from("la línea activa del LRC no se calcula bien"));
        }
        let plain = lyrics::parse("Sin tiempos\nSegunda línea");
        if plain.is_synced() || !plain.has_text() {
            return Err(String::from("el texto sin tiempos no se reconoce"));
        }
        println!("OK letras: LRC con tiempos, línea activa y texto sin tiempos");
    }

    // 5c-ter. Normalización: etiqueta ReplayGain a ganancia lineal.
    {
        let parsed = parse_gain("+6.0 dB").ok_or_else(|| String::from("no se lee «+6.0 dB»"))?;
        if (parsed - 6.0).abs() > 0.001 || (db_to_gain(parsed) - 1.9953).abs() > 0.001 {
            return Err(String::from(
                "la normalización de volumen calcula mal la ganancia",
            ));
        }
        if parse_gain("sin número").is_some() {
            return Err(String::from(
                "la normalización acepta una etiqueta sin número",
            ));
        }
        println!("OK normalización: +6 dB → ×1,995");
    }

    // 5c-quater. Registro de errores: se escribe y se rota al crecer.
    {
        let log_test = std::env::temp_dir().join("music-player-check-errores.log");
        let _ = std::fs::remove_file(&log_test);
        logfile::write_at(&log_test, "Prueba de aviso.");
        let text = std::fs::read_to_string(&log_test).unwrap_or_default();
        let _ = std::fs::remove_file(&log_test);
        if !text.contains("Prueba de aviso.") || !text.contains("UTC") {
            return Err(String::from("el registro de errores no escribe la línea"));
        }
        println!("OK registro: aviso con fecha guardado en errores.log");
    }

    // 5c-quinquies. Pistas descargadas: viven en los datos, no en la caché.
    {
        let dir = yt_cache_dir();
        if !dir.starts_with(data_dir()) || dir.starts_with(yt_legacy_cache_dir()) {
            return Err(String::from(
                "las pistas descargadas siguen en la carpeta de caché",
            ));
        }
        println!("OK pistas: se guardan en {} y no en la caché", dir.display());
    }

    // 5c-sexies. Traslado de las pistas antiguas de la caché a los datos.
    {
        let base = std::env::temp_dir().join(format!("music-player-check-yt-{}", std::process::id()));
        let old = base.join("cache").join("yt");
        let new = base.join("datos").join("yt");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&old).map_err(|e| format!("no se pudo crear la caché de prueba: {e}"))?;
        std::fs::write(old.join("abcdefghijk.m4a"), b"audio")
            .map_err(|e| format!("no se pudo escribir la pista de prueba: {e}"))?;
        move_files(&old, &new);
        let moved = new.join("abcdefghijk.m4a").is_file() && !old.join("abcdefghijk.m4a").exists();
        let _ = std::fs::remove_dir_all(&base);
        if !moved {
            return Err(String::from("las pistas antiguas no se mueven a la carpeta de datos"));
        }
        println!("OK traslado: las pistas de la caché pasan a la carpeta de datos");
    }

    // 5d. Apariencia: tema, acento, densidad y ventana guardados y recuperados.
    let settings_test = std::env::temp_dir().join("music-player-check-settings.txt");
    let appearance = Settings {
        kind: ThemeKind::Sepia,
        accent: 4,
        density: Density::Wide,
        window: Some((40.0, 60.0, 1024.0, 700.0)),
        background: Some(String::from("/tmp/music-player-check-bg.png")),
        background_opacity: 0.6,
        image_theme: true,
        scale: 1.2,
        reduce_motion: true,
        home_widgets: HomeWidget::ALL
            .iter()
            .map(|widget| (*widget, true, false))
            .collect(),
        watched_folders: vec![
            String::from("/tmp/music-player-check-folder"),
            String::from("/otra/carpeta"),
        ],
        now_queue: false,
        watch_subfolders: false,
        lang: None,
    };
    save_settings_at(&settings_test, &appearance);
    let appearance_loaded = load_settings_at(&settings_test);
    let _ = std::fs::remove_file(&settings_test);
    if appearance_loaded != appearance {
        return Err(String::from(
            "los ajustes de apariencia no se guardan y recuperan correctamente",
        ));
    }
    // 5d-bis. Más «Ahora suena»: cola lateral, pantalla completa y favorito.
    {
        if !Settings::default().now_queue || appearance_loaded.now_queue {
            return Err(String::from(
                "la cola lateral de «Ahora suena» no se guarda en los ajustes",
            ));
        }
        if escape_action(true, true) != EscapeAction::LeaveFullscreen
            || escape_action(false, true) != EscapeAction::CloseNowPlaying
            || escape_action(false, false) != EscapeAction::None
        {
            return Err(String::from(
                "Esc no sale primero de pantalla completa y luego de «Ahora suena»",
            ));
        }
        let lib = vec![
            LibraryEntry {
                path: PathBuf::from("/musica/uno.mp3"),
                title: String::from("Uno"),
                artist: String::from("Ana"),
                album: String::new(),
                duration_secs: 61.0,
                cover: None,
                yt_id: None,
            },
            LibraryEntry {
                path: PathBuf::from("/musica/dos.mp3"),
                title: String::from("Dos"),
                artist: String::from("Ana"),
                album: String::new(),
                duration_secs: 62.0,
                cover: None,
                yt_id: None,
            },
        ];
        if library_index_of(&lib, Path::new("/musica/dos.mp3")) != Some(1)
            || library_index_of(&lib, Path::new("/musica/tres.mp3")).is_some()
        {
            return Err(String::from(
                "el favorito de «Ahora suena» no encuentra la pista en la biblioteca",
            ));
        }
        println!("OK ahora suena: cola lateral guardada, F11 y Esc en su orden, y favorito de la pista actual");

        // 5d-ter. Carpetas vigiladas: subcarpetas sí o no y aviso de nuevas.
        if !Settings::default().watch_subfolders || appearance_loaded.watch_subfolders {
            return Err(String::from(
                "la casilla «Incluir subcarpetas» no se guarda en los ajustes",
            ));
        }
        let root = std::env::temp_dir().join("music-player-check-watch");
        let sub = root.join("sub");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&sub)
            .map_err(|e| format!("no se pudo crear la carpeta de prueba: {e}"))?;
        std::fs::write(root.join("arriba.mp3"), b"")
            .map_err(|e| format!("no se pudo escribir la pista de prueba: {e}"))?;
        std::fs::write(sub.join("abajo.mp3"), b"")
            .map_err(|e| format!("no se pudo escribir la pista de prueba: {e}"))?;
        let mut all = Vec::new();
        discover_tracks_in(&root, true, &mut all);
        let mut top = Vec::new();
        discover_tracks_in(&root, false, &mut top);
        let _ = std::fs::remove_dir_all(&root);
        if all.len() != 2 || top != vec![root.join("arriba.mp3")] {
            return Err(format!(
                "con subcarpetas se esperaban 2 pistas y sin ellas 1; hubo {} y {}",
                all.len(),
                top.len()
            ));
        }
        if scan_notice(3, true) != "3 pistas nuevas en Carpetas vigiladas"
            || scan_notice(1, true) != "1 pista nueva en Carpetas vigiladas"
            || scan_notice(2, false) != "2 canciones añadidas"
        {
            return Err(String::from(
                "el aviso de pistas nuevas en Carpetas vigiladas no sale bien",
            ));
        }
        println!("OK carpetas vigiladas: con subcarpetas entran las dos pistas, sin ellas solo la de arriba, y aviso de pistas nuevas");
    }
    let sepia = theme_from(ThemeKind::Sepia, 4, Density::Wide);
    if sepia.cover_size != 158.0 || sepia.row_height != 54.0 {
        return Err(String::from("la densidad no cambia el tema"));
    }

    // Contraste AA: texto y acento legibles en todos los temas y acentos, y
    // tinta de los botones rellenos legible sobre el acento.
    for kind in ThemeKind::ALL {
        for accent in 0..ACCENTS.len() {
            let theme = theme_from(kind, accent, Density::Normal);
            for (name, fg, min) in [
                ("texto", theme.text, 7.0),
                ("texto secundario", theme.text_secondary, 4.5),
                ("acento", theme.accent, 4.5),
            ] {
                for (surface, bg) in [
                    ("fondo", theme.background),
                    ("superficie", theme.surface),
                    ("tarjeta", theme.card_background),
                ] {
                    let ratio = contrast_ratio(fg, bg);
                    if ratio < min {
                        return Err(format!(
                            "contraste insuficiente en {:?}/{}: {name} sobre {surface} = {ratio:.2}:1 (mínimo {min}:1)",
                            kind, ACCENTS[accent].name
                        ));
                    }
                }
            }
            let ink = ink_on(theme.accent);
            if contrast_ratio(ink, theme.accent) < 4.5 {
                return Err(format!(
                    "la tinta de los botones no se lee bien sobre el acento de {:?}/{} ",
                    kind, ACCENTS[accent].name
                ));
            }
        }
    }
    println!("OK apariencia: tema, acento, densidad y ventana guardados y recuperados");
    println!("OK contraste: textos y acentos cumplen AA en los 5 temas y 7 acentos");

    // 5d. Tema a partir de una foto: la mitad azul, la mitad naranja.
    let palette_file = std::env::temp_dir().join("music-player-check-palette.png");
    let mut sample_image = image::RgbImage::new(32, 32);
    for (x, _y, pixel) in sample_image.enumerate_pixels_mut() {
        *pixel = if x < 16 {
            image::Rgb([32, 76, 214])
        } else {
            image::Rgb([240, 140, 30])
        };
    }
    image::DynamicImage::ImageRgb8(sample_image)
        .save(&palette_file)
        .map_err(|err| format!("no se pudo escribir la imagen de prueba: {err}"))?;
    let palette = image_palette(&palette_file.to_string_lossy());
    let _ = std::fs::remove_file(&palette_file);
    let Some(palette) = palette else {
        return Err(String::from("no se pudieron sacar colores de la foto"));
    };
    if palette.accent.is_none() || palette.secondary.is_none() {
        return Err(String::from(
            "la foto de prueba debería dar dos colores de acento",
        ));
    }
    let dark = apply_image_palette(CustomTheme::dark(), Some(palette), ThemeKind::Dark);
    if dark.accent == CustomTheme::dark().accent
        || dark.background == CustomTheme::dark().background
    {
        return Err(String::from("los colores de la foto no llegan al tema"));
    }
    println!("OK tema de foto: acento y fondos sacados de dos colores dominantes");

    // Fondo de «Ahora suena»: el degradado sale del color de la portada y
    // oscurece hacia abajo; una portada gris da grises.
    let teal = np_palette(&image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        16,
        16,
        image::Rgb([20, 150, 120]),
    )));
    let teal_hue = rgb_to_hsv(teal.0.r(), teal.0.g(), teal.0.b()).0;
    let teal_bottom = rgb_to_hsv(teal.1.r(), teal.1.g(), teal.1.b()).0;
    let hue_gap = (teal_hue - teal_bottom).abs().min(360.0 - (teal_hue - teal_bottom).abs());
    if hue_gap > 20.0 || teal.0.g() <= teal.0.r() || teal.1.g() <= teal.1.r() {
        return Err(String::from(
            "el fondo de Ahora suena no toma el color de la portada",
        ));
    }
    let teal_luma = teal.0.g() as u32 + teal.0.r() as u32 + teal.0.b() as u32;
    let bottom_luma = teal.1.g() as u32 + teal.1.r() as u32 + teal.1.b() as u32;
    if bottom_luma >= teal_luma {
        return Err(String::from(
            "el fondo de Ahora suena no se oscurece hacia abajo",
        ));
    }
    let gray = np_palette(&image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        16,
        16,
        image::Rgb([128, 128, 128]),
    )));
    if gray.0.r() != gray.0.g() || gray.0.g() != gray.0.b() {
        return Err(String::from(
            "una portada gris no da un fondo gris en Ahora suena",
        ));
    }
    println!("OK Ahora suena: fondo degradado del color de la portada, oscuro abajo");

    // Temas guardados: guardar y recuperar.
    let themes_test = std::env::temp_dir().join("music-player-check-themes.txt");
    let saved_list = vec![
        SavedTheme {
            name: String::from("Mi tema"),
            kind: ThemeKind::Sepia,
            accent: 2,
            density: Density::Compact,
            background: Some(String::from("/tmp/foto.png")),
            background_opacity: 0.4,
            image_theme: true,
        },
        SavedTheme {
            name: String::from("Otro"),
            kind: ThemeKind::Dark,
            accent: 0,
            density: Density::Wide,
            background: None,
            background_opacity: 0.35,
            image_theme: false,
        },
    ];
    save_themes_at(&themes_test, &saved_list);
    let loaded_list = load_themes_at(&themes_test);
    let _ = std::fs::remove_file(&themes_test);
    if loaded_list != saved_list {
        return Err(String::from("los temas guardados no se recuperan bien"));
    }
    println!("OK temas guardados: guardados y recuperados correctamente");

    // Contadores de escuchas para la pestaña de Inicio.
    let stats_test = std::env::temp_dir().join("music-player-check-stats.txt");
    let mut plays = PlayStats::default();
    plays.counts.insert(String::from("/tmp/uno.mp3"), 3_u64);
    plays.counts.insert(String::from("/tmp/dos.mp3"), 7_u64);
    plays.seconds.insert(String::from("/tmp/uno.mp3"), 420_u64);
    save_plays_at(&stats_test, &plays);
    let plays_back = load_plays_at(&stats_test);
    let _ = std::fs::remove_file(&stats_test);
    if plays_back != plays {
        return Err(String::from(
            "los contadores de escuchas no se guardan y recuperan bien",
        ));
    }
    println!("OK escuchas: veces y segundos guardados y recuperados");

    // 5c-ter. Historial: hora y ruta de las últimas reproducciones.
    let history_test = std::env::temp_dir().join("music-player-check-history.txt");
    let history = vec![
        (1_760_000_000_i64, PathBuf::from("/tmp/uno.mp3")),
        (1_760_000_120_i64, PathBuf::from("/tmp/dos.mp3")),
    ];
    save_history_at(&history_test, &history);
    let history_back = load_history_at(&history_test);
    let _ = std::fs::remove_file(&history_test);
    if history_back != history {
        return Err(String::from(
            "el historial de reproducciones no se guarda y recupera bien",
        ));
    }
    println!("OK historial: últimas reproducciones guardadas");

    // 5c-bis. Inicio: orden, visibilidad y ancho de los widgets persisten.
    let home_test = std::env::temp_dir().join("music-player-check-home.txt");
    let mut home_settings = Settings::default();
    home_settings.home_widgets = vec![
        (HomeWidget::Top, true, true),
        (HomeWidget::Queue, false, false),
        (HomeWidget::Continue, true, false),
    ];
    for widget in HomeWidget::ALL {
        if !home_settings
            .home_widgets
            .iter()
            .any(|(known, _, _)| *known == widget)
        {
            home_settings.home_widgets.push((widget, true, false));
        }
    }
    save_settings_at(&home_test, &home_settings);
    let home_back = load_settings_at(&home_test);
    let _ = std::fs::remove_file(&home_test);
    if home_back.home_widgets != home_settings.home_widgets {
        return Err(String::from(
            "el tablero de Inicio no guarda el orden, la visibilidad y el ancho",
        ));
    }
    println!("OK inicio: widgets guardados y recuperados");

    // 5d-bis. Listas M3U: duración/título por pista y rutas relativas.
    let m3u_entry = LibraryEntry {
        path: PathBuf::from("/musica/uno.mp3"),
        title: String::from("Uno"),
        artist: String::from("Ana"),
        album: String::new(),
        duration_secs: 61.6,
        cover: None,
        yt_id: None,
    };
    let (m3u, count) = m3u_text(std::slice::from_ref(&m3u_entry), &[0]);
    if count != 1
        || !m3u.starts_with("#EXTM3U\n#EXTINF:62,Ana - Uno\n/musica/uno.mp3\n")
    {
        return Err(String::from(
            "la exportación M3U no escribe bien la duración y el título",
        ));
    }
    let parsed = parse_m3u(
        "#EXTM3U\n#EXTINF:62,Ana - Uno\nuno.mp3\n/musica/dos.mp3\n",
        Some(Path::new("/lista")),
    );
    if parsed
        != vec![
            PathBuf::from("/lista/uno.mp3"),
            PathBuf::from("/musica/dos.mp3"),
        ]
    {
        return Err(String::from(
            "la importación M3U no resuelve las rutas relativas",
        ));
    }
    println!("OK listas M3U: datos por pista y rutas relativas");

    // 5e. Búsqueda global: sin tildes, sin distinguir mayúsculas y con ñ.
    let search_entry = LibraryEntry {
        path: PathBuf::from("/tmp/busqueda.mp3"),
        title: String::from("Canción de la Niña"),
        artist: String::from("José Ángel"),
        album: String::from("Año Ñandú"),
        duration_secs: 1.0,
        cover: None,
        yt_id: None,
    };
    if !matches_filter(&normalize("cancion"), &search_entry)
        || !matches_filter(&normalize("JOSÉ"), &search_entry)
        || !matches_filter(&normalize("nandu"), &search_entry)
        || !matches_filter("", &search_entry)
        || matches_filter(&normalize("rock"), &search_entry)
    {
        return Err(String::from(
            "la búsqueda no ignora tildes ni mayúsculas",
        ));
    }
    if normalize("ÁÉÍÓÚ ÜÑ Ç") != "aeiou un c" {
        return Err(String::from("normalize no quita bien las tildes"));
    }
    println!("OK búsqueda: «cancion», «JOSÉ» y «nandu» encuentran «Canción», «José» y «Ñandú»");

    // 5f. Integración con el escritorio: SMTC en Windows, MPRIS en Linux.
    if cfg!(windows) {
        match mpris::bus_check() {
            Ok(name) => println!("OK SMTC: {name}"),
            Err(err) => {
                return Err(format!("no se pudo anunciar APOLO por SMTC: {err}"))
            }
        }
    } else if cfg!(not(unix)) {
        println!("OMITIDO: integración de escritorio (solo Linux/Windows)");
    } else if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        println!("OMITIDO: MPRIS (sin bus de sesión)");
    } else {
        match mpris::bus_check() {
            Ok(name) => println!("OK MPRIS: {name} registrado y liberado"),
            Err(err) => {
                return Err(format!("no se pudo anunciar APOLO por MPRIS: {err}"))
            }
        }
    }

    let rate = 44_100u32;
    let mut filters = [Biquad::identity(); 10];
    // Banda de 62 Hz (índice 1) a +6 dB, como antes con la de 60 Hz.
    let boosted = EQ_BANDS
        .iter()
        .position(|freq| (*freq - 62.0).abs() < 1.0)
        .ok_or_else(|| String::from("falta la banda de 62 Hz en el ecualizador"))?;
    if eq_loaded.gains.len() != 10 {
        return Err(String::from("el ecualizador no tiene 10 bandas"));
    }
    for (index, freq) in EQ_BANDS.iter().enumerate() {
        filters[index] = Biquad::peaking(
            rate as f32,
            *freq,
            1.1,
            if index == boosted { 6.0 } else { 0.0 },
        );
    }
    let mut before = 0.0f64;
    let mut after = 0.0f64;
    for frame in 0..rate as usize {
        let t = frame as f32 / rate as f32;
        let tone = 0.3 * (2.0 * std::f32::consts::PI * 60.0 * t).sin();
        let mut value = tone;
        for filter in filters.iter_mut() {
            value = filter.process(value);
        }
        if frame > rate as usize / 2 {
            before += (tone as f64) * (tone as f64);
            after += (value as f64) * (value as f64);
        }
    }
    let ratio = (after / before).sqrt();
    if !(1.5..2.5).contains(&ratio) {
        return Err(format!(
            "el ecualizador no realza 60 Hz como esperaba (factor {ratio:.2})"
        ));
    }
    println!("OK ecualizador: +6 dB en 60 Hz → señal x{ratio:.2}");

    // 6. Carátula en archivo aparte (miniaturas de YouTube).
    let wav = Path::new("music/tone-a.wav");
    let sidecar = wav.with_extension("jpg");
    image::RgbImage::from_pixel(8, 8, image::Rgb([120, 90, 220]))
        .save_with_format(&sidecar, image::ImageFormat::Jpeg)
        .map_err(|e| format!("no se pudo crear la carátula de prueba: {e}"))?;
    let with_cover = metadata_from_path(wav);
    let _ = std::fs::remove_file(&sidecar);
    match with_cover {
        Some(entry) if entry.cover.is_some() => {
            println!("OK carátula: jpg junto a la pista detectado")
        }
        _ => return Err(String::from("no se detecta la carátula en archivo aparte")),
    }

    // 6b. Carátula automática: respuesta falsa de iTunes → portada junto a la pista.
    {
        let json = r#"{"resultCount":1,"results":[{"wrapperType":"track","artworkUrl100":"https:\/\/is1-ssl.mzstatic.com\/image\/thumb\/abc\/100x100bb.jpg"}]}"#;
        let art = parse_itunes_artwork(json)
            .ok_or_else(|| String::from("no se lee la carátula de una respuesta de iTunes"))?;
        if art != "https://is1-ssl.mzstatic.com/image/thumb/abc/600x600bb.jpg" {
            return Err(format!("la URL de la carátula de iTunes sale mal: {art}"));
        }
        if parse_itunes_artwork("{\"resultCount\":0,\"results\":[]}").is_some() {
            return Err(String::from(
                "una respuesta de iTunes sin resultados dio una carátula",
            ));
        }
        let url = itunes_search_url("Canción ñ", "Ana María");
        if !url.starts_with("https://itunes.apple.com/search?term=")
            || !url.contains("Canci%C3%B3n%20%C3%B1%20Ana%20Mar%C3%ADa")
            || !url.contains("entity=song")
        {
            return Err(String::from(
                "la URL de búsqueda de iTunes no se construye bien",
            ));
        }
        let dir = std::env::temp_dir().join(format!(
            "music-player-check-cover-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("no se pudo crear la carpeta de prueba: {e}"))?;
        let track = dir.join("pista.wav");
        std::fs::copy("music/tone-a.wav", &track)
            .map_err(|e| format!("no se pudo copiar la pista de prueba: {e}"))?;
        let image = [0xFFu8, 0xD8, 0xFF, 0xD9];
        let saved = write_cover_sidecar(&track, &image);
        let read = std::fs::read(track.with_extension("jpg")).unwrap_or_default();
        let meta = metadata_from_path(&track);
        let _ = std::fs::remove_dir_all(&dir);
        if !saved || read != image || meta.and_then(|e| e.cover).as_deref() != Some(&image[..]) {
            return Err(String::from(
                "la carátula de iTunes no se guarda junto a la pista",
            ));
        }
        let make = |path: &str, cover: Option<Vec<u8>>| LibraryEntry {
            path: PathBuf::from(path),
            title: String::from("Pista"),
            artist: String::from("Artista"),
            album: String::new(),
            duration_secs: 1.0,
            cover,
            yt_id: None,
        };
        let lib = vec![
            make("/tmp/con-caratula.mp3", Some(vec![1, 2, 3])),
            make("/tmp/sin-caratula.mp3", None),
        ];
        if cover_targets(&lib) != vec![1] {
            return Err(String::from(
                "la búsqueda de carátulas no respeta las que ya existen",
            ));
        }
        println!("OK carátula automática: respuesta de iTunes leída y portada guardada junto a la pista");
    }

    // 6c. Copia de seguridad: exportar a zip, borrar e importar deja lo mismo.
    {
        if backup_entry_allowed("../fuera.txt")
            || backup_entry_allowed("lyrics/../fuera.txt")
            || backup_entry_allowed("/etc/passwd")
            || !backup_entry_allowed("settings.txt")
            || !backup_entry_allowed("lyrics/uno.lrc")
        {
            return Err(String::from(
                "la copia de seguridad acepta o rechaza mal las rutas del zip",
            ));
        }
        let base = std::env::temp_dir().join(format!(
            "music-player-check-backup-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("datos");
        std::fs::create_dir_all(dir.join("lyrics"))
            .map_err(|e| format!("no se pudo crear la carpeta de prueba: {e}"))?;
        let samples = [
            ("library.txt", "/musica/uno.mp3\n"),
            ("playlists.txt", "[Favoritas]\n/musica/uno.mp3\n"),
            ("queue.txt", "pos=0\nsecs=0.000\npaused=true\n/musica/uno.mp3\n"),
            ("settings.txt", "theme=dark\n"),
            ("audio.txt", "eq=on\n"),
            ("favorites.txt", "/musica/uno.mp3\n"),
            ("stats.txt", "2|30|/musica/uno.mp3\n"),
            ("history.txt", "1700000000|/musica/uno.mp3\n"),
        ];
        for (name, content) in samples {
            std::fs::write(dir.join(name), content)
                .map_err(|e| crate::i18n::trf("no se pudo escribir {name}: {e}", &[crate::i18n::Arg::Named("name", &(name)), crate::i18n::Arg::Named("e", &(e))]))?;
        }
        std::fs::write(dir.join("lyrics").join("uno.lrc"), "[00:01.00]Hola\n")
            .map_err(|e| format!("no se pudo escribir la letra de prueba: {e}"))?;
        let zip_path = base.join("copia.zip");
        let exported = export_backup_zip(&zip_path, &dir)?;
        let _ = std::fs::remove_dir_all(&dir);
        let imported = import_backup_zip(&zip_path, &dir)?;
        let mut same = exported == 9 && imported == 9;
        for (name, content) in samples {
            same = same && std::fs::read_to_string(dir.join(name)).unwrap_or_default() == content;
        }
        same = same
            && std::fs::read_to_string(dir.join("lyrics").join("uno.lrc")).unwrap_or_default()
                == "[00:01.00]Hola\n";
        let _ = std::fs::remove_dir_all(&base);
        if !same {
            return Err(String::from(
                "la copia de seguridad no se exporta e importa con los mismos datos",
            ));
        }
        println!("OK copia de seguridad: 9 archivos exportados a zip, borrados e importados igual");
    }

    // 7. Discord Rich Presence (solo se informa de la configuración).
    {
        match discord_client_id() {
            Some(_) => println!("Discord: client id configurado (actividad activa)"),
            None => println!(
                "OMITIDO: Discord (define DISCORD_CLIENT_ID o ~/.config/music-player/discord_client_id)"
            ),
        }
    }

    Ok(())
}

/// Conecta con Discord y mantiene una actividad de prueba unos segundos.
fn run_discord_test() -> i32 {
    let Some(id) = discord_client_id() else {
        println!(
            "sin client id: define DISCORD_CLIENT_ID o ~/.config/music-player/discord_client_id"
        );
        return 1;
    };

    let (status_tx, status_rx) = std::sync::mpsc::channel();
    let tx = spawn_presence_worker(id, status_tx);
    let _ = tx.send(PresenceCmd::Playing {
        title: String::from("Prueba de presencia"),
        artist: String::from("Music Player"),
        album: String::new(),
        elapsed_secs: 0.0,
        duration_secs: 300.0,
    });

    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        match status_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(PresenceStatus::Connected) => {
                println!(
                    "Discord: conectado y actividad enviada. Manteniéndola 10 s: mírala ahora en tu perfil."
                );
                std::thread::sleep(Duration::from_secs(10));
                return 0;
            }
            Ok(PresenceStatus::Error(err)) => {
                println!("Discord: {err}");
                return 1;
            }
            Ok(_) => {}
            Err(_) => {
                if std::time::Instant::now() > deadline {
                    println!("Discord: sin respuesta del hilo de presencia");
                    return 1;
                }
            }
        }
    }
}

/// En Windows el .exe es de consola (así `--check` puede imprimir), pero al
/// abrirlo como aplicación se oculta esa ventana negra.
#[cfg(windows)]
fn hide_console_if_gui() {
    let cli = std::env::args().any(|arg| arg == "--check" || arg == "--discord-test");
    if cli {
        return;
    }
    use windows_sys::Win32::System::Console::GetConsoleWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    unsafe {
        let hwnd = GetConsoleWindow();
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Arranque de la aplicación: lo llama `main.rs`.
pub fn run_desktop() -> eframe::Result<()> {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        // Asocia el proceso con el AppUserModelID del instalador para que SMTC
        // y la barra de tareas agrupen la ventana correctamente.
        let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from("APOLO.MusicPlayer")) };
    }
    #[cfg(windows)]
    hide_console_if_gui();

    logfile::install_panic_hook();

    if std::env::args().any(|arg| arg == "--discord-test") {
        std::process::exit(run_discord_test());
    }

    if std::env::args().any(|arg| arg == "--check") {
        println!("APOLO {APP_VERSION} · {APP_CODENAME}");
        match run_check() {
            Ok(()) => {
                println!("== TODO OK ==");
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("FALLO: {err}");
                std::process::exit(1);
            }
        }
    }

    let settings = load_settings();
    let english = match settings.lang {
        Some(lang) => lang == Lang::En,
        None => crate::i18n::system_english(),
    };
    crate::i18n::set_english(english);
    let (width, height) = settings
        .window
        .map(|(_, _, width, height)| (width.max(720.0), height.max(520.0)))
        .unwrap_or((980.0, 660.0));

    let app_title = format!("APOLO {APP_VERSION} · {APP_CODENAME}");
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([width, height])
        .with_min_inner_size([720.0, 520.0])
        .with_title(&app_title)
        .with_app_id("apolo");
    if let Some((x, y, _, _)) = settings.window {
        viewport = viewport.with_position([x, y]);
    }
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        &app_title,
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

