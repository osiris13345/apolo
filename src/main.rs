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

mod ui;

use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use eframe::egui;
use egui::{Align2, Color32, FontId, Sense, Vec2};
use global_hotkey::hotkey::{Code, HotKey};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use lofty::prelude::*;
use rodio::{OutputStream, OutputStreamHandle, Sink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::formats::{FormatOptions, FormatReader, Track};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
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
            text_secondary: Color32::from_rgb(97, 102, 124),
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
            ThemeKind::Dark => "Oscuro",
            ThemeKind::Light => "Claro",
            ThemeKind::Oled => "OLED",
            ThemeKind::Sepia => "Sepia",
            ThemeKind::Midnight => "Medianoche",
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
            Density::Compact => "Compacto",
            Density::Normal => "Normal",
            Density::Wide => "Amplio",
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

/// Ajustes de apariencia guardados en `settings.txt`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub kind: ThemeKind,
    pub accent: usize,
    pub density: Density,
    /// Posición y tamaño de la ventana guardados (x, y, ancho, alto).
    pub window: Option<(f32, f32, f32, f32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            kind: ThemeKind::Dark,
            accent: 0,
            density: Density::Normal,
            window: None,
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
    theme
}

fn settings_file() -> PathBuf {
    data_dir().join("settings.txt")
}

/// `theme=`, `accent=`, `density=` y `window=x,y,ancho,alto`.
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
            "window" => {
                let parts: Vec<f32> = value
                    .split(',')
                    .filter_map(|part| part.trim().parse::<f32>().ok())
                    .collect();
                if parts.len() == 4 && parts[2] > 0.0 && parts[3] > 0.0 {
                    settings.window = Some((parts[0], parts[1], parts[2], parts[3]));
                }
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
    ];
    if let Some((x, y, width, height)) = settings.window {
        lines.push(format!("window={x:.0},{y:.0},{width:.0},{height:.0}"));
    }
    write_lines(path, &lines);
}

fn save_settings(settings: &Settings) {
    save_settings_at(&settings_file(), settings);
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
        .unwrap_or_else(|| String::from("Sin título"));

    Some(LibraryEntry {
        path: path.to_path_buf(),
        title: title.filter(|t| !t.is_empty()).unwrap_or(file_stem),
        artist: artist.filter(|a| !a.is_empty()).unwrap_or_else(|| String::from("Desconocido")),
        album: album.unwrap_or_default(),
        duration_secs: tagged.properties().duration().as_secs_f64(),
        cover,
        yt_id: None,
    })
}

/// Recorre `dir` en profundidad y devuelve los archivos de audio admitidos.
fn discover_tracks(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            discover_tracks(&path, out);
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
    Equalizer,
    Palette,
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
            painter.line_segment([ip(rect, 0.10, 0.28), ip(rect, 0.66, 0.60)], stroke);
            painter.line_segment([ip(rect, 0.10, 0.72), ip(rect, 0.66, 0.40)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.90, 0.74),
                Vec2::new(1.0, 0.55),
                rect.width() * 0.30,
                stroke,
            );
            arrow_head(
                painter,
                ip(rect, 0.90, 0.26),
                Vec2::new(1.0, -0.55),
                rect.width() * 0.30,
                stroke,
            );
        }
        Icon::RepeatAll | Icon::RepeatOne | Icon::RepeatOff => {
            painter.line_segment([ip(rect, 0.26, 0.30), ip(rect, 0.78, 0.30)], stroke);
            painter.line_segment([ip(rect, 0.78, 0.30), ip(rect, 0.78, 0.42)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.78, 0.50),
                Vec2::new(0.0, 1.0),
                rect.width() * 0.15,
                stroke,
            );
            painter.line_segment([ip(rect, 0.74, 0.70), ip(rect, 0.22, 0.70)], stroke);
            painter.line_segment([ip(rect, 0.22, 0.70), ip(rect, 0.22, 0.58)], stroke);
            arrow_head(
                painter,
                ip(rect, 0.22, 0.50),
                Vec2::new(0.0, -1.0),
                rect.width() * 0.15,
                stroke,
            );
            if icon == Icon::RepeatOne {
                painter.text(
                    ip(rect, 0.50, 0.50),
                    Align2::CENTER_CENTER,
                    "1",
                    FontId::proportional(rect.width() * 0.36),
                    color,
                );
            }
            if icon == Icon::RepeatOff {
                painter.line_segment([ip(rect, 0.13, 0.87), ip(rect, 0.87, 0.13)], stroke);
            }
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
            bar(0.16, 0.45, 0.16, 0.45, 0.04);
            bar(0.55, 0.84, 0.16, 0.45, 0.04);
            bar(0.16, 0.45, 0.55, 0.84, 0.04);
            bar(0.55, 0.84, 0.55, 0.84, 0.04);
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
            fill(vec![
                ip(rect, 0.14, 0.40),
                ip(rect, 0.30, 0.40),
                ip(rect, 0.46, 0.22),
                ip(rect, 0.46, 0.78),
                ip(rect, 0.30, 0.60),
                ip(rect, 0.14, 0.60),
            ]);
            painter.line_segment([ip(rect, 0.54, 0.36), ip(rect, 0.64, 0.50)], stroke);
            painter.line_segment([ip(rect, 0.64, 0.50), ip(rect, 0.54, 0.64)], stroke);
            painter.line_segment([ip(rect, 0.66, 0.28), ip(rect, 0.78, 0.50)], stroke);
            painter.line_segment([ip(rect, 0.78, 0.50), ip(rect, 0.66, 0.72)], stroke);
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
            painter.circle_stroke(ip(rect, 0.50, 0.33), rect.width() * 0.16, stroke);
            let mut arc = Vec::new();
            for step in 0..=14 {
                let angle = (190.0 + 5.7 * step as f32).to_radians();
                arc.push(egui::pos2(
                    rect.center().x + rect.width() * 0.30 * angle.cos(),
                    rect.center().y + rect.height() * 0.22 - rect.height() * 0.28 * angle.sin(),
                ));
            }
            painter.add(egui::Shape::line(arc, stroke));
        }
        Icon::Equalizer => {
            for (x, level) in [(0.26_f32, 0.38_f32), (0.50, 0.68), (0.74, 0.30)] {
                painter.line_segment([ip(rect, x, 0.14), ip(rect, x, 0.86)], stroke);
                painter.circle_filled(ip(rect, x, level), rect.width() * 0.09, color);
            }
        }
        Icon::Palette => {
            painter.circle_stroke(rect.center(), rect.width() * 0.36, stroke);
            for (x, y) in [(0.38_f32, 0.40_f32), (0.62, 0.40), (0.50, 0.64)] {
                painter.circle_filled(ip(rect, x, y), rect.width() * 0.07, color);
            }
        }
    }
}

/// Botón de icono con animación de hover: halo, escala suave y tooltip.
fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    size: f32,
    color: Color32,
    active: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);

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

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botón principal redondo (play/pausa) con halo que crece al pasar el ratón.
fn play_button(ui: &mut egui::Ui, playing: bool, accent: Color32, ink: Color32) -> egui::Response {
    let size = 38.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.15);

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

    if playing {
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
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

/// Carpeta de datos (`~/.local/share/music-player`).
fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("music-player")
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

/// Guarda la cola (`pos=N` y una ruta por línea) para retomarla al abrir.
fn save_queue_at(path: &Path, paths: &[PathBuf], position: usize) {
    let mut lines = vec![format!("pos={position}")];
    lines.extend(paths.iter().map(|p| p.to_string_lossy().into_owned()));
    write_lines(path, &lines);
}

fn save_queue(paths: &[PathBuf], position: usize) {
    save_queue_at(&queue_file(), paths, position);
}

fn load_queue_at(path: &Path) -> (Vec<PathBuf>, usize) {
    let mut paths = Vec::new();
    let mut position = 0usize;
    for line in read_lines(path) {
        if let Some(value) = line.strip_prefix("pos=") {
            position = value.trim().parse().unwrap_or(0);
        } else {
            paths.push(PathBuf::from(line));
        }
    }
    (paths, position)
}

fn load_queue() -> (Vec<PathBuf>, usize) {
    load_queue_at(&queue_file())
}

/// Bandas del ecualizador, en Hz.
pub const EQ_BANDS: [f32; 5] = [60.0, 230.0, 910.0, 3500.0, 14000.0];
/// Etiquetas cortas de cada banda para la interfaz.
pub const EQ_LABELS: [&str; 5] = ["60", "230", "910", "3.5k", "14k"];

/// Ajustes del ecualizador (ganancia en dB por banda).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSettings {
    pub enabled: bool,
    pub gains: [f32; 5],
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            gains: [0.0; 5],
        }
    }
}

fn audio_settings_file() -> PathBuf {
    data_dir().join("audio.txt")
}

fn load_audio_settings_at(path: &Path) -> (EqSettings, f32) {
    let mut eq = EqSettings::default();
    let mut crossfade = 0.0_f32;
    for line in read_lines(path) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "eq" => eq.enabled = value.trim().eq_ignore_ascii_case("on"),
            "crossfade" => crossfade = value.trim().parse().unwrap_or(0.0),
            other => {
                if let Some(index) = other.strip_prefix("band").and_then(|i| i.parse::<usize>().ok())
                {
                    if let (Some(slot), Ok(gain)) =
                        (eq.gains.get_mut(index), value.trim().parse::<f32>())
                    {
                        *slot = gain.clamp(-12.0, 12.0);
                    }
                }
            }
        }
    }
    (eq, crossfade.clamp(0.0, 12.0))
}

fn load_audio_settings() -> (EqSettings, f32) {
    load_audio_settings_at(&audio_settings_file())
}

fn save_audio_settings_at(path: &Path, eq: &EqSettings, crossfade: f32) {
    let mut lines = vec![
        format!("eq={}", if eq.enabled { "on" } else { "off" }),
        format!("crossfade={crossfade:.2}"),
    ];
    for (index, gain) in eq.gains.iter().enumerate() {
        lines.push(format!("band{index}={gain:.2}"));
    }
    write_lines(path, &lines);
}

fn save_audio_settings(eq: &EqSettings, crossfade: f32) {
    save_audio_settings_at(&audio_settings_file(), eq, crossfade);
}

// ---------------------------------------------------------------------------
// YouTube Music (a través de yt-dlp)
// ---------------------------------------------------------------------------
//
// YouTube Music no tiene API pública: la búsqueda y el audio se obtienen de
// yt-dlp, que descarga la pista a una caché local en m4a (AAC). A partir de
// ahí la pista es un archivo más y funciona el seek como en cualquier otra.

/// Resultado de una búsqueda en YouTube Music.
#[derive(Clone, Debug)]
struct SearchResult {
    id: String,
    title: String,
    channel: String,
}

/// Mensajes del hilo que importa una playlist o álbum.
enum ImportMsg {
    Resolved(usize),
    Track(Result<(SearchResult, PathBuf), String>),
    Done,
    Failed(String),
}

fn yt_dlp_available() -> bool {
    Command::new("yt-dlp")
        .arg("--version")
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Carpeta de caché de las pistas de YouTube (m4a).
fn yt_cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("music-player").join("yt")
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
    let url = format!("https://music.youtube.com/search?q={}", urlencode(query));
    let output = Command::new("yt-dlp")
        .args([
            "--no-warnings",
            "--flat-playlist",
            "--playlist-end",
            "15",
            "--print",
            "%(id)s|||%(title)s|||%(channel)s",
        ])
        .arg(&url)
        .output()
        .map_err(|e| format!("no se pudo ejecutar yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("error desconocido");
        return Err(format!("la búsqueda falló: {last}"));
    }

    Ok(parse_yt_lines(&String::from_utf8_lossy(&output.stdout)))
}

/// Convierte la salida `id|||título|||canal` de yt-dlp en resultados.
fn parse_yt_lines(text: &str) -> Vec<SearchResult> {
    let mut results = Vec::new();
    for line in text.lines() {
        let mut parts = line.split("|||");
        let (Some(id), Some(title)) = (parts.next(), parts.next()) else {
            continue;
        };
        let channel = parts.next().unwrap_or("");
        if id.is_empty() || title.is_empty() || title == "NA" {
            continue;
        }
        results.push(SearchResult {
            id: id.to_string(),
            title: title.to_string(),
            channel: if channel == "NA" {
                String::new()
            } else {
                channel.to_string()
            },
        });
    }
    results
}

/// Resuelve una playlist, álbum o enlace de YouTube Music en sus pistas.
fn yt_resolve(url: &str) -> Result<Vec<SearchResult>, String> {
    let output = Command::new("yt-dlp")
        .args([
            "--no-warnings",
            "--flat-playlist",
            "--playlist-end",
            "100",
            "--print",
            "%(id)s|||%(title)s|||%(channel)s",
        ])
        .arg(url)
        .output()
        .map_err(|e| format!("no se pudo ejecutar yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("error desconocido");
        return Err(format!("no se pudo leer el enlace: {last}"));
    }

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
    let _ = Command::new("yt-dlp")
        .args([
            "--no-warnings",
            "--skip-download",
            "--write-thumbnail",
            "--convert-thumbnails",
            "jpg",
            "-o",
        ])
        .arg(dir.join("%(id)s.%(ext)s"))
        .arg(format!("https://music.youtube.com/watch?v={video_id}"))
        .output();
}

fn yt_fetch(video_id: &str) -> Result<PathBuf, String> {
    let path = yt_cache_path(video_id);
    if path.is_file() {
        yt_fetch_thumbnail(video_id);
        return Ok(path);
    }

    let dir = yt_cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("no se pudo crear {}: {e}", dir.display()))?;

    let output = Command::new("yt-dlp")
        .args([
            "--no-warnings",
            "--no-playlist",
            "-x",
            "--audio-format",
            "m4a",
            "--audio-quality",
            "5",
            "--embed-metadata",
            "--write-thumbnail",
            "--convert-thumbnails",
            "jpg",
            "-o",
        ])
        .arg(dir.join("%(id)s.%(ext)s"))
        .arg(format!("https://music.youtube.com/watch?v={video_id}"))
        .output()
        .map_err(|e| format!("no se pudo ejecutar yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("error desconocido");
        return Err(format!("no se pudo descargar la pista: {last}"));
    }

    if path.is_file() {
        Ok(path)
    } else {
        Err(String::from(
            "yt-dlp terminó pero no generó el archivo m4a esperado",
        ))
    }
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
    let output = Command::new("yt-dlp")
        .args([
            "--no-warnings",
            "--skip-download",
            "--print",
            "%(track)s|||%(artist)s|||%(title)s|||%(uploader)s",
        ])
        .arg(format!("https://music.youtube.com/watch?v={video_id}"))
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum PresenceStatus {
    Disabled,
    Connecting,
    Connected,
    Error,
}

/// Client ID de Discord desde `DISCORD_CLIENT_ID` o desde
/// `~/.config/music-player/discord_client_id`.
fn discord_client_id() -> Option<String> {
    if let Ok(id) = std::env::var("DISCORD_CLIENT_ID") {
        let id = id.trim().to_string();
        if !id.is_empty() {
            return Some(id);
        }
    }

    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let text = std::fs::read_to_string(base.join("music-player").join("discord_client_id")).ok()?;
    let id = text.trim().to_string();
    if id.is_empty() {
        None
    } else {
        Some(id)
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
        format!("{artist} — {album}")
    }
}

fn spawn_presence_worker(
    client_id: String,
    status: Sender<PresenceStatus>,
) -> Sender<PresenceCmd> {
    let (tx, rx) = std::sync::mpsc::channel::<PresenceCmd>();
    std::thread::spawn(move || {
        let mut client: Option<DiscordIpcClient> = None;
        let mut last_cmd: Option<PresenceCmd> = None;

        let _ = status.send(PresenceStatus::Connecting);

        loop {
            // `recv_timeout` permite reintentar la conexión aunque no haya
            // cambios de pista (p. ej. si Discord se abre después que la app).
            let cmd = match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(cmd) => Some(cmd),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            };

            if let Some(cmd) = cmd {
                last_cmd = Some(cmd);
            } else if client.is_some() {
                continue;
            }

            if client.is_none() {
                let mut candidate = DiscordIpcClient::new(&client_id).ok();
                let connected = match candidate.as_mut() {
                    Some(candidate) => candidate.connect().is_ok(),
                    None => false,
                };
                if connected {
                    client = candidate;
                    let _ = status.send(PresenceStatus::Connected);
                } else {
                    let _ = status.send(PresenceStatus::Error);
                    continue;
                }
            }

            // Tras reconectar se reenvía el último estado conocido.
            let Some(cmd) = last_cmd.clone() else {
                continue;
            };
            let Some(ipc) = client.as_mut() else {
                continue;
            };

            let sent = match &cmd {
                PresenceCmd::Clear => ipc.clear_activity().is_ok(),
                PresenceCmd::Paused {
                    title,
                    artist,
                    album,
                } => {
                    let state = presence_state(artist, album);
                    let payload = activity::Activity::new()
                        .details(title)
                        .state(&state);
                    ipc.set_activity(payload).is_ok()
                }
                PresenceCmd::Playing {
                    title,
                    artist,
                    album,
                    elapsed_secs,
                    duration_secs,
                } => {
                    let state = presence_state(artist, album);
                    let start = now_ms() - (*elapsed_secs * 1000.0) as i64;
                    let mut stamps = activity::Timestamps::new().start(start);
                    if *duration_secs > 0.5 {
                        stamps = stamps.end(start + (*duration_secs * 1000.0) as i64);
                    }
                    let payload = activity::Activity::new()
                        .details(title)
                        .state(&state)
                        .timestamps(stamps);
                    ipc.set_activity(payload).is_ok()
                }
            };

                        // Si Discord se cerró o rechazó el mensaje, se reintenta más tarde.
            if !sent {
                client = None;
                let _ = status.send(PresenceStatus::Error);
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
    playing: bool,
    /// Volumen de salida (0..1).
    volume: f32,
    output: Option<(OutputStream, OutputStreamHandle)>,
    cover: Option<egui::TextureHandle>,
    cover_for: Option<PathBuf>,
    /// Ajustes del ecualizador, compartidos con el audio en curso.
    eq: Arc<Mutex<EqSettings>>,
    /// Fundido cruzado activo (si lo hay).
    fade: Option<FadeState>,
}

impl PlayerState {
    fn elapsed(&self) -> f64 {
        self.sink
            .as_ref()
            .map(|s| s.get_pos().as_secs_f64())
            .unwrap_or(0.0)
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
                sink.set_volume(self.volume * t);
            }
            fade.old.set_volume(self.volume * (1.0 - t));
            (t >= 1.0, t)
        }) else {
            return;
        };
        if done {
            self.cancel_fade();
            if let Some(sink) = self.sink.as_ref() {
                sink.set_volume(self.volume);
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
        let Some((samples, sample_rate)) = decode_stereo(&entry.path, 0.0) else {
            return false;
        };
        let Ok(sink) = Sink::try_new(&handle) else {
            return false;
        };
        sink.append(EqSource::new(
            StereoSource::new(samples, sample_rate),
            sample_rate,
            self.eq.clone(),
        ));
        sink.set_volume(0.0);
        sink.play();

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

        let Some((samples, sample_rate)) = decode_stereo(&entry.path, seek_secs) else {
            self.playing = false;
            return false;
        };

        let sink = match Sink::try_new(&handle) {
            Ok(sink) => sink,
            Err(_) => {
                self.playing = false;
                return false;
            }
        };
        sink.append(EqSource::new(
            StereoSource::new(samples, sample_rate),
            sample_rate,
            self.eq.clone(),
        ));
        sink.set_volume(self.volume);
        sink.play();

        self.sink = Some(sink);
        self.playing = true;
        self.cover = None;
        self.cover_for = None;
        true
    }

    /// Cambia el volumen (0..1) y lo aplica al sonido en curso.
    fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(sink) = &self.sink {
            sink.set_volume(self.volume);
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
            } else {
                if let Some(sink) = self.sink.as_ref() {
                    sink.play();
                }
                self.playing = true;
            }
        } else if !self.queue.is_empty() {
            self.start_track(self.queue_position, 0.0);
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
        self.playing = false;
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
#[derive(Clone)]
enum Action {
    ScanDefault,
    AddFolder(String),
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
    SearchYt,
    PlayYt(usize),
    ImportYt,
    ToggleShuffle,
    CycleLoop,
    PlayLibrary(usize),
    AddToPlaylist(usize),
    CreatePlaylist,
    PlayPlaylist(usize),
    DeletePlaylist(usize),
    PlayPlaylistTrack(usize, usize),
    SetView(View),
    OpenPlaylist(usize),
    SetVolume(f32),
    RepairYtTitles,
    QueueMoveUp(usize),
    QueueMoveDown(usize),
    QueueRemove(usize),
    PlayCollection(Vec<usize>),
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

/// Sección que se muestra en el panel central.
#[derive(Clone, PartialEq, Eq)]
enum View {
    Library,
    Albums,
    Artists,
    Album(String),
    Artist(String),
    Queue,
    YouTube,
    Playlist(usize),
}

pub struct App {
    theme: CustomTheme,
    st: PlayerState,
    /// Ruta escrita por el usuario para añadir una carpeta concreta.
    path_input: String,
    /// `false` si no se pudo abrir ningún dispositivo de audio.
    audio_ok: bool,
    /// Contexto de egui para despertar la interfaz desde los hilos de trabajo.
    ctx: egui::Context,
    /// `false` si `yt-dlp` no está disponible.
    yt_ok: bool,
    search_input: String,
    search_results: Vec<SearchResult>,
    search_rx: Option<Receiver<Result<Vec<SearchResult>, String>>>,
    downloading: Option<String>,
    download_rx: Option<Receiver<Result<(SearchResult, PathBuf), String>>>,
    /// Enlace de playlist/álbum a importar.
    import_input: String,
    import_rx: Option<Receiver<ImportMsg>>,
    import_total: usize,
    import_done: usize,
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
    /// Texto del buscador superior.
    filter: String,
    /// Miniaturas ya decodificadas (`None` si la portada no se pudo leer).
    thumbs: std::collections::HashMap<PathBuf, Option<egui::TextureHandle>>,
    /// Canal del hilo que repara títulos de YouTube (mientras trabaja).
    repair_rx: Option<Receiver<RepairMsg>>,
    repair_done: usize,
    repair_total: usize,
    /// Ajustes del ecualizador (compartidos con el audio en curso).
    eq: Arc<Mutex<EqSettings>>,
    /// Ventana de ecualizador y fundido abierta.
    eq_window: bool,
    /// Segundos de fundido cruzado (0 = desactivado).
    crossfade_secs: f32,
    /// Gestor de teclas multimedia (se conserva vivo mientras la app funciona).
    _hotkeys: Option<GlobalHotKeyManager>,
    /// Acciones pedidas por las teclas multimedia, pendientes de aplicar.
    hotkey_actions: Arc<Mutex<Vec<Action>>>,
    /// Pide el foco del buscador en el siguiente fotograma (Ctrl+F).
    focus_search: bool,
    /// Apariencia elegida (tema, acento, densidad y ventana).
    settings: Settings,
    /// Ventana de apariencia abierta.
    appearance_window: bool,
    /// Última vez que se guardó la geometría de la ventana.
    window_save_at: Option<Instant>,
    /// Firma de la cola ya guardada, para no escribir el archivo en cada frame.
    queue_sig: u64,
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
            LoopMode::All => "todas",
            LoopMode::One => "una",
        }
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut st = PlayerState::default();
        st.volume = 1.0;
        if let Ok(output) = OutputStream::try_default() {
            st.output = Some(output);
        }
        let audio_ok = st.output.is_some();

        // Biblioteca guardada de sesiones anteriores.
        for line in read_lines(&library_file()) {
            let path = PathBuf::from(&line);
            if path.is_file() && !st.library.iter().any(|entry| entry.path == path) {
                if let Some(entry) = metadata_from_path(&path) {
                    st.library.push(entry);
                }
            }
        }
        let (saved_queue, saved_position) = load_queue();
        let mut restored = Vec::new();
        for path in saved_queue {
            if let Some(index) = st.library.iter().position(|entry| entry.path == path) {
                if !restored.contains(&index) {
                    restored.push(index);
                }
            }
        }
        if !restored.is_empty() {
            st.queue_position = saved_position.min(restored.len() - 1);
            st.queue = restored;
        } else if !st.library.is_empty() {
            st.queue = (0..st.library.len()).collect();
        }

        let settings = load_settings();
        let theme = theme_from(settings.kind, settings.accent, settings.density);

        let (eq_settings, crossfade_secs) = load_audio_settings();
        let eq = Arc::new(Mutex::new(eq_settings));
        st.eq = eq.clone();
        let (hotkeys, hotkey_actions) = Self::setup_media_keys(cc.egui_ctx.clone());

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

        let app = Self {
            theme,
            st,
            path_input: String::new(),
            audio_ok,
            ctx: cc.egui_ctx.clone(),
            yt_ok: yt_dlp_available(),
            search_input: String::new(),
            search_results: Vec::new(),
            search_rx: None,
            downloading: None,
            download_rx: None,
            import_input: String::new(),
            import_rx: None,
            import_total: 0,
            import_done: 0,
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
            view: View::Library,
            filter: String::new(),
            thumbs: std::collections::HashMap::new(),
            repair_rx: None,
            repair_done: 0,
            repair_total: 0,
            eq,
            eq_window: false,
            crossfade_secs,
            _hotkeys: hotkeys,
            hotkey_actions,
            focus_search: false,
            settings,
            appearance_window: false,
            window_save_at: None,
            queue_sig: 0,
        };

        // Conectar ya al arrancar y borrar la actividad de una sesión anterior.
        if let Some(tx) = app.presence.as_ref() {
            let _ = tx.send(PresenceCmd::Clear);
        }
        app
    }

    /// Recalcula el tema con los ajustes actuales y los guarda en disco.
    fn refresh_theme(&mut self) {
        self.theme = theme_from(self.settings.kind, self.settings.accent, self.settings.density);
        save_settings(&self.settings);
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
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            dirs.push(home.join("Music"));
            dirs.push(home.join("music"));
        }
        dirs
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::ScanDefault => {
                for dir in Self::default_folders() {
                    if dir.is_dir() {
                        self.st.add_path(&dir);
                    }
                }
                save_library(&self.st.library);
            }
            Action::AddFolder(path) => {
                let path = path.trim().to_string();
                if !path.is_empty() {
                    self.st.add_path(Path::new(&path));
                    save_library(&self.st.library);
                }
            }
            Action::Select(queue_idx) => {
                self.st.start_track(queue_idx, 0.0);
            }
            Action::PlayPause => self.st.toggle_play(),
            Action::Next => {
                self.st.next_track();
            }
            Action::Prev => {
                self.st.prev_track();
            }
            Action::Stop => self.st.stop(),
            Action::Seek(secs) => self.st.seek(secs),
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
            Action::SearchYt => self.start_search(),
            Action::PlayYt(index) => self.play_yt(index),
            Action::ImportYt => self.start_import(),
            Action::ToggleShuffle => self.shuffle = !self.shuffle,
            Action::CycleLoop => self.loop_mode = self.loop_mode.next(),
            Action::PlayLibrary(index) => self.play_library_index(index),
            Action::AddToPlaylist(index) => self.add_to_playlist(index),
            Action::CreatePlaylist => self.create_playlist(),
            Action::PlayPlaylist(index) => self.play_playlist(index),
            Action::DeletePlaylist(index) => self.delete_playlist(index),
            Action::PlayPlaylistTrack(index, track) => {
                let indices = self.queue_from_playlist(index);
                if indices.is_empty() {
                    self.status = Some(String::from("La playlist no tiene pistas disponibles."));
                } else {
                    self.st.queue = indices;
                    self.st.queue_position = 0;
                    let position = track.min(self.st.queue.len() - 1);
                    self.st.start_track(position, 0.0);
                }
            }
            Action::SetView(view) => self.view = view,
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
            Action::PlayCollection(indices) => {
                if !indices.is_empty() {
                    self.st.queue = indices;
                    self.st.queue_position = 0;
                    self.st.start_track(0, 0.0);
                }
            }
        }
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

    /// Guarda la cola cuando cambia (retoma la reproducción al reabrir).
    fn persist_queue(&mut self) {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.st.queue_position.hash(&mut hasher);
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
        let paths: Vec<PathBuf> = self
            .st
            .queue
            .iter()
            .filter_map(|&index| self.st.library.get(index).map(|entry| entry.path.clone()))
            .collect();
        save_queue(&paths, self.st.queue_position);
    }

    /// Registra las teclas multimedia del teclado como atajos globales.
    ///
    /// El gestor avisa del evento desde su propio hilo: ahí se guarda la acción
    /// y se pide repintar, para que funcione aunque la ventana esté minimizada.
    fn setup_media_keys(
        ctx: egui::Context,
    ) -> (Option<GlobalHotKeyManager>, Arc<Mutex<Vec<Action>>>) {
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
        let (space, next, prev, louder, quieter, focus) = ctx.input(|input| {
            let command = input.modifiers.command;
            (
                input.key_pressed(egui::Key::Space),
                command && input.key_pressed(egui::Key::ArrowRight),
                command && input.key_pressed(egui::Key::ArrowLeft),
                command && input.key_pressed(egui::Key::ArrowUp),
                command && input.key_pressed(egui::Key::ArrowDown),
                command && input.key_pressed(egui::Key::F),
            )
        });

        if focus {
            self.focus_search = true;
        }
        if typing {
            return;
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
                    || entry.artist.eq_ignore_ascii_case("desconocido");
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
                "No hay títulos pendientes: todo tiene nombre y artista.",
            ));
            return;
        }

        let total = targets.len();
        self.repair_done = 0;
        self.repair_total = total;
        self.status = Some(format!("Reparando títulos… (0/{total})"));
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
                    self.status = Some(format!(
                        "Reparando títulos… ({}/{})",
                        self.repair_done, self.repair_total
                    ));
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
                format!("Títulos actualizados ({failed} pistas sin datos en YouTube)")
            } else {
                String::from("Títulos actualizados")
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
                "Crea o selecciona una playlist antes de añadir canciones.",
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
            self.status = Some(String::from("Canción añadida a la playlist."));
        }
    }

    fn create_playlist(&mut self) {
        let name = self.new_playlist_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        if self.playlists.iter().any(|playlist| playlist.name == name) {
            self.status = Some(String::from("Ya existe una playlist con ese nombre."));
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
            self.status = Some(String::from("La playlist no tiene pistas disponibles."));
            return;
        }
        self.st.queue = indices;
        self.st.queue_position = 0;
        self.st.start_track(0, 0.0);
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

    fn start_search(&mut self) {
        let query = self.search_input.trim().to_string();
        if query.is_empty() || self.searching() {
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

    /// Reproduce un resultado de búsqueda; lo descarga si aún no está en caché.
    fn play_yt(&mut self, index: usize) {
        let Some(result) = self.search_results.get(index).cloned() else {
            return;
        };

        // Si ya está en la cola, se reproduce sin volver a descargar.
        let existing = self
            .st
            .queue
            .iter()
            .position(|&lib| self.st.library[lib].yt_id.as_deref() == Some(result.id.as_str()));
        if let Some(queue_idx) = existing {
            self.st.start_track(queue_idx, 0.0);
            return;
        }

        let path = yt_cache_path(&result.id);
        if path.is_file() {
            self.add_yt_track(result, path);
            return;
        }
        if self.downloading.is_some() {
            self.status = Some(String::from("Ya hay una descarga en curso, espera a que termine."));
            return;
        }

        self.status = None;
        self.downloading = Some(result.title.clone());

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
                self.add_yt_track(result, path);
            }
            Ok(Err(err)) => {
                self.download_rx = None;
                self.downloading = None;
                self.status = Some(err);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.download_rx = None;
                self.downloading = None;
            }
        }
    }

    /// Añade la pista descargada a la biblioteca y a la cola, y la reproduce.
    fn add_yt_track(&mut self, result: SearchResult, path: PathBuf) {
        let queue_idx = self.register_yt_track(result, path);
        self.st.start_track(queue_idx, 0.0);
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

    // -- Importar playlist o álbum ------------------------------------------

    fn start_import(&mut self) {
        let url = self.import_input.trim().to_string();
        if url.is_empty() || self.import_rx.is_some() {
            return;
        }
        self.status = None;
        self.import_total = 0;
        self.import_done = 0;

        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            match yt_resolve(&url) {
                Ok(list) if list.is_empty() => {
                    let _ = tx.send(ImportMsg::Failed(String::from(
                        "el enlace no contiene pistas reconocibles",
                    )));
                }
                Ok(list) => {
                    let _ = tx.send(ImportMsg::Resolved(list.len()));
                    ctx.request_repaint();
                    for item in list {
                        let _ = tx.send(ImportMsg::Track(yt_fetch(&item.id).map(|path| (item, path))));
                        ctx.request_repaint();
                    }
                    let _ = tx.send(ImportMsg::Done);
                }
                Err(err) => {
                    let _ = tx.send(ImportMsg::Failed(err));
                }
            }
            ctx.request_repaint();
        });
        self.import_rx = Some(rx);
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
            }
            ImportMsg::Track(Ok((result, path))) => {
                let idle = !self.st.playing && self.st.current().is_none();
                let queue_idx = self.register_yt_track(result, path);
                self.import_done += 1;
                if idle && self.import_done == 1 {
                    self.st.start_track(queue_idx, 0.0);
                }
            }
            ImportMsg::Track(Err(err)) => {
                self.import_done += 1;
                self.status = Some(err);
            }
            ImportMsg::Done => {
                self.import_rx = None;
                self.import_total = 0;
            }
            ImportMsg::Failed(err) => {
                self.import_rx = None;
                self.import_total = 0;
                self.status = Some(err);
            }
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
        self.st.cover_for = Some(path);

        let Some(bytes) = bytes else {
            return;
        };
        let Ok(image) = image::load_from_memory(&bytes) else {
            return;
        };
        let rgba = image.thumbnail(512, 512).to_rgba8();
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
        self.apply_style(ctx);
        self.load_cover(ctx);
        self.poll_search();
        self.poll_download();
        self.poll_import();
        self.poll_presence_status();
        self.poll_repair();
        self.sync_presence();

        self.handle_shortcuts(ctx);
        self.track_window(ctx);
        self.st.tick_fade();
        // Al final de una pista: fundido cruzado, repetir, aleatorio o parar.
        self.maybe_crossfade();
        self.handle_track_end();
        self.persist_queue();

        if self.st.fade.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
        } else if self.st.playing
            || self.searching()
            || self.downloading.is_some()
            || self.import_rx.is_some()
            || self.repair_rx.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        let mut actions = self.poll_media_keys();
        actions.extend(self.ui_shell(ctx));
        for action in actions {
            self.apply(action);
        }
    }
}

/// Icono de la ventana, incrustado en el binario.
fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/apolo-icon.jpeg");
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

/// Fuente de rodio sobre un buffer estéreo entrelazado.
struct StereoSource {
    samples: Vec<f32>,
    pos: usize,
    sample_rate: u32,
}

impl StereoSource {
    fn new(samples: Vec<f32>, sample_rate: u32) -> Self {
        Self {
            samples,
            pos: 0,
            sample_rate,
        }
    }
}

impl Iterator for StereoSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = *self.samples.get(self.pos)?;
        self.pos += 1;
        Some(sample)
    }
}

impl rodio::Source for StereoSource {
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
        let frames = (self.samples.len() / 2) as f64;
        Some(Duration::from_secs_f64(frames / self.sample_rate.max(1) as f64))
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
struct EqSource {
    inner: StereoSource,
    filters: [[Biquad; 5]; 2],
    channel: usize,
    sample_rate: u32,
    shared: Arc<Mutex<EqSettings>>,
    applied: EqSettings,
    counter: u32,
}

impl EqSource {
    fn new(inner: StereoSource, sample_rate: u32, shared: Arc<Mutex<EqSettings>>) -> Self {
        let applied = *shared.lock().unwrap_or_else(|error| error.into_inner());
        let mut source = Self {
            inner,
            filters: [[Biquad::identity(); 5]; 2],
            channel: 0,
            sample_rate,
            shared,
            applied,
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

impl Iterator for EqSource {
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
        }
        let channel = self.channel;
        self.channel ^= 1;
        if !self.applied.enabled {
            return Some(sample);
        }
        let mut value = sample;
        for filter in self.filters[channel].iter_mut() {
            value = filter.process(value);
        }
        Some(value.clamp(-1.0, 1.0))
    }
}

impl rodio::Source for EqSource {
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

/// Decodifica `path` a muestras estéreo `f32`, saltando `skip_secs` segundos.
fn decode_stereo(path: &Path, skip_secs: f64) -> Option<(Vec<f32>, u32)> {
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
    let mut decoder = get_codecs()
        .make(&track.codec_params, &Default::default())
        .ok()?;

    let sample_rate = track.codec_params.sample_rate.unwrap_or(44_100);
    let channels = track
        .codec_params
        .channels
        .map(|c| c.count())
        .unwrap_or(2)
        .max(1);

    let mut raw: Vec<f32> = Vec::new();
    loop {
        let packet = match probed.format.next_packet() {
            Ok(packet) => packet,
            Err(_) => break,
        };
        if packet.track_id() != track.id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(_) => break,
        };
        let spec = *decoded.spec();
        let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buffer.copy_interleaved_ref(decoded);
        raw.extend_from_slice(buffer.samples());
    }

    if raw.is_empty() {
        return None;
    }

    let mut stereo: Vec<f32> = Vec::with_capacity(raw.len() / channels * 2);
    if channels == 1 {
        for &sample in &raw {
            stereo.push(sample);
            stereo.push(sample);
        }
    } else {
        for frame in raw.chunks_exact(channels) {
            stereo.push(frame[0]);
            stereo.push(frame[1]);
        }
    }

    let skip = ((skip_secs.max(0.0) * sample_rate as f64) as usize).saturating_mul(2);
    if skip >= stereo.len() {
        return None;
    }
    if skip > 0 {
        stereo.drain(..skip);
    }

    Some((stereo, sample_rate))
}

// ---------------------------------------------------------------------------
// Arranque
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Autocomprobación sin interfaz (`cargo run -- --check`)
// ---------------------------------------------------------------------------

fn wait_until_finished(st: &PlayerState, timeout: Duration) -> Result<Duration, String> {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if st.sink.as_ref().map(|s| s.empty()).unwrap_or(true) {
            return Ok(start.elapsed());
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
    st.seek(999.0);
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
    let first = wait_until_finished(&st, Duration::from_secs(20))?;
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

    let second = wait_until_finished(&st, Duration::from_secs(20))?;
    println!("OK reproducción: pista 2 sonó {:.2}s", second.as_secs_f64());

    st.stop();

    // Fundido cruzado: la pista 2 entra mientras la 1 se apaga.
    if !st.start_track(0, 0.0) {
        return Err(String::from("no se pudo iniciar la pista 1 para el fundido"));
    }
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

    // 4. YouTube Music (solo búsqueda; descargar tarda y gasta red).
    if yt_dlp_available() {
        let results = yt_search("daft punk")?;
        if results.is_empty() {
            return Err(String::from("la búsqueda en YouTube Music no devolvió resultados"));
        }
        println!(
            "OK YouTube Music: {} resultados (primero: «{}»)",
            results.len(),
            results[0].title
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
            "OK YouTube Music: {} → {:.1}s a {rate} Hz, decodificada en {:.1}s",
            cached
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
            samples.len() as f64 / (rate as f64 * 2.0),
            started.elapsed().as_secs_f64()
        );
    } else {
        println!("OMITIDO: YouTube Music (yt-dlp no instalado)");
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

    // 5b. Cola: guardar posición y pistas, y volver a leerlas.
    let queue_test = std::env::temp_dir().join("music-player-check-queue.txt");
    let queue_paths = vec![PathBuf::from("/tmp/x.mp3"), PathBuf::from("/tmp/y.mp3")];
    save_queue_at(&queue_test, &queue_paths, 1);
    let (loaded_paths, loaded_pos) = load_queue_at(&queue_test);
    let _ = std::fs::remove_file(&queue_test);
    if loaded_paths != queue_paths || loaded_pos != 1 {
        return Err(String::from(
            "la cola no se guarda y recupera correctamente",
        ));
    }
    println!("OK cola: 2 pistas y posición 1 guardadas y recuperadas");

    // 5c. Ecualizador y fundido: ajustes guardados y filtro que realza.
    let audio_test = std::env::temp_dir().join("music-player-check-audio.txt");
    let eq_sample = EqSettings {
        enabled: true,
        gains: [3.0, 0.0, -2.0, 1.5, 4.0],
    };
    save_audio_settings_at(&audio_test, &eq_sample, 5.0);
    let (eq_loaded, crossfade_loaded) = load_audio_settings_at(&audio_test);
    let _ = std::fs::remove_file(&audio_test);
    if eq_loaded != eq_sample || (crossfade_loaded - 5.0).abs() > 0.01 {
        return Err(String::from(
            "los ajustes de audio no se guardan y recuperan correctamente",
        ));
    }
    println!("OK audio: ecualizador y fundido de 5 s guardados y recuperados");

    // 5d. Apariencia: tema, acento, densidad y ventana guardados y recuperados.
    let settings_test = std::env::temp_dir().join("music-player-check-settings.txt");
    let appearance = Settings {
        kind: ThemeKind::Sepia,
        accent: 4,
        density: Density::Wide,
        window: Some((40.0, 60.0, 1024.0, 700.0)),
    };
    save_settings_at(&settings_test, &appearance);
    let appearance_loaded = load_settings_at(&settings_test);
    let _ = std::fs::remove_file(&settings_test);
    if appearance_loaded != appearance {
        return Err(String::from(
            "los ajustes de apariencia no se guardan y recuperan correctamente",
        ));
    }
    let sepia = theme_from(ThemeKind::Sepia, 4, Density::Wide);
    if sepia.cover_size != 158.0 || sepia.row_height != 54.0 {
        return Err(String::from("la densidad no cambia el tema"));
    }
    println!("OK apariencia: tema, acento, densidad y ventana guardados y recuperados");

    let rate = 44_100u32;
    let mut filters = [Biquad::identity(); 5];
    for (index, freq) in EQ_BANDS.iter().enumerate() {
        filters[index] = Biquad::peaking(rate as f32, *freq, 1.1, if index == 0 { 6.0 } else { 0.0 });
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

    // 7. Discord Rich Presence (solo se informa de la configuración).
    match discord_client_id() {
        Some(_) => println!("Discord: client id configurado (actividad activa)"),
        None => println!(
            "OMITIDO: Discord (define DISCORD_CLIENT_ID o ~/.config/music-player/discord_client_id)"
        ),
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
            Ok(PresenceStatus::Error) => {
                println!("Discord: no se pudo conectar (¿está Discord abierto?)");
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

fn main() -> eframe::Result<()> {
    if std::env::args().any(|arg| arg == "--discord-test") {
        std::process::exit(run_discord_test());
    }

    if std::env::args().any(|arg| arg == "--check") {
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
    let (width, height) = settings
        .window
        .map(|(_, _, width, height)| (width.max(720.0), height.max(520.0)))
        .unwrap_or((980.0, 660.0));

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([width, height])
        .with_min_inner_size([720.0, 520.0])
        .with_title("APOLO")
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
        "APOLO",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
