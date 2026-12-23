//! Interfaz tipo dashboard: barra superior con buscador, panel lateral de
//! navegación y playlists, cabecera con portada grande, lista de pistas y barra
//! de reproducción inferior.

use super::{
    fmt_time, matches_filter, normalize, paint_icon, save_audio_settings, Accessible, Action, App,
    remove_eq_preset, upsert_eq_preset, Confirm, CustomTheme, Density, Icon, PresenceStatus,
    ThemeKind, View, ACCENTS, EQ_FIXED_PRESETS, EQ_LABELS, hsv_color, image_palette, ink_on,
    motion, HomeWidget, APP_CODENAME, APP_VERSION,
};
use egui::{Align, Align2, Color32, FontId, Rect, RichText, Sense, Vec2};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Por debajo de este ancho lógico la cabecera pasa a una sola columna.
const NARROW_MAX_WIDTH: f32 = 700.0;

/// Anillo de foco del teclado alrededor de un control rectangular.
fn focus_ring(
    ui: &egui::Ui,
    rect: Rect,
    response: &egui::Response,
    color: Color32,
    radius: f32,
) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            egui::CornerRadius::same(radius.clamp(0.0, 255.0) as u8),
            egui::Stroke::new(2.0_f32, color),
            egui::StrokeKind::Inside,
        );
    }
}

/// Chips de tema de la ventana de apariencia.
fn theme_chips(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    current: ThemeKind,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        for kind in ThemeKind::ALL {
            let response = appearance_chip(ui, kind.label(), current == kind, theme.accent, theme)
                .a11y_selected(kind.label(), current == kind);
            if response.clicked() {
                actions.push(Action::SetThemeKind(kind));
            }
        }
    });
}

/// Chips de densidad (Compacto / Normal / Amplio).
fn density_chips(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    current: Density,
    actions: &mut Vec<Action>,
) {
    ui.horizontal(|ui| {
        for density in Density::ALL {
            let response = appearance_chip(ui, density.label(), current == density, theme.accent, theme)
                .a11y_selected(density.label(), current == density);
            if response.clicked() {
                actions.push(Action::SetDensity(density));
            }
        }
    });
}

/// Paleta de acentos de la ventana de apariencia.
fn accent_swatches(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    current: usize,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        for (index, palette) in ACCENTS.iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
            let response = response.a11y_selected(
                crate::i18n::trf("Acento {}", &[crate::i18n::Arg::Pos(&(crate::i18n::tr(palette.name)))]),
                current == index,
            );
            let painter = ui.painter();
            let accent = Color32::from_rgb(palette.accent.0, palette.accent.1, palette.accent.2);
            let secondary =
                Color32::from_rgb(palette.secondary.0, palette.secondary.1, palette.secondary.2);
            painter.circle_filled(rect.center(), 11.5, accent);
            painter.circle_filled(rect.center(), 5.0, secondary);
            if current == index {
                painter.circle_stroke(
                    rect.center(),
                    14.0,
                    egui::Stroke::new(1.6_f32, theme.text),
                );
            }
            if response.has_focus() {
                painter.circle_stroke(
                    rect.center(),
                    15.5,
                    egui::Stroke::new(2.0_f32, theme.accent),
                );
            }
            if response.on_hover_text(crate::i18n::tr(palette.name)).clicked() {
                actions.push(Action::SetAccent(index));
            }
        }
    });
}

/// Rótulo pequeño de sección de la ventana de apariencia.
fn appearance_label(ui: &mut egui::Ui, text: &str, theme: &CustomTheme) {
    ui.label(RichText::new(text).size(9.0).color(theme.text_secondary));
    ui.add_space(4.0);
}

/// Botón de acción principal. Sustituye a `ui.button`, que dibuja el gris por
/// defecto de egui y desentonaba con las cápsulas del resto de la interfaz.
fn accent_button(ui: &mut egui::Ui, text: &str, theme: &CustomTheme) -> egui::Response {
    let font = FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, theme.text);
    let size = Vec2::new(galley.size().x + 32.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.12));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if hover > 0.01 {
            theme.accent.gamma_multiply(1.0 + 0.10 * hover)
        } else {
            theme.accent
        };
        painter.rect_filled(rect, 9.0, fill);
        painter.galley(
            egui::pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
            galley,
            on_accent(theme),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botón compacto de selección de la ventana de apariencia.
fn appearance_chip(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    accent: Color32,
    theme: &CustomTheme,
) -> egui::Response {
    let text_color = if selected { on_accent(theme) } else { theme.text };
    let response = ui.add(
        egui::Button::new(RichText::new(text).size(11.0).color(text_color))
            .fill(if selected { accent } else { theme.card_background })
            .stroke(egui::Stroke::new(
                1.0_f32,
                if selected {
                    accent
                } else {
                    theme.text_secondary.gamma_multiply(0.45)
                },
            ))
            .corner_radius(egui::CornerRadius::same(9))
            .min_size(Vec2::new(0.0, 26.0)),
    );
    focus_ring(ui, response.rect, &response, accent, 9.0);
    response
}

/// Botón de acción destructiva (borrar), en tono rojizo para distinguirlo.
fn danger_chip(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let color = Color32::from_rgb(236, 128, 128);
    let response = ui.add(
        egui::Button::new(RichText::new(text).size(11.0).color(color))
            .fill(Color32::TRANSPARENT)
            .stroke(egui::Stroke::new(1.0_f32, color.gamma_multiply(0.45)))
            .corner_radius(egui::CornerRadius::same(9))
            .min_size(Vec2::new(0.0, 26.0)),
    );
    focus_ring(ui, response.rect, &response, color, 9.0);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Decodifica la foto de fondo, reduciéndola si es enorme.
///
/// Devuelve la imagen nítida y, si tiene zonas transparentes, una copia muy
/// difuminada que rellena el panel por detrás.
fn load_background(
    ctx: &egui::Context,
    path: &str,
) -> Option<(egui::TextureHandle, Option<egui::TextureHandle>)> {
    let image = image::open(Path::new(path)).ok()?;
    let image = if image.width().max(image.height()) > 1600 {
        image.resize(1600, 1600, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    // La copia difuminada solo hace falta cuando la imagen deja ver el fondo
    // (PNG con transparencia). Con una foto opaca sumaría opacidad encima.
    let translucent = rgba.as_raw().chunks_exact(4).any(|pixel| pixel[3] < 255);
    let pixels = rgba.into_raw();
    let front = ctx.load_texture(
        "fondo",
        egui::ColorImage::from_rgba_unmultiplied(size, &pixels),
        egui::TextureOptions::LINEAR,
    );
    if !translucent {
        return Some((front, None));
    }

    // Miniatura difuminada: al escalarla pierde detalle y queda como un fondo
    // ambiente del color de la propia foto.
    let small = image.thumbnail(96, 96).to_rgba8();
    let blurred = image::imageops::blur(&small, 5.0);
    let bsize = [blurred.width() as usize, blurred.height() as usize];
    let bpixels = blurred.into_raw();
    let blur = ctx.load_texture(
        "fondo-difuso",
        egui::ColorImage::from_rgba_unmultiplied(bsize, &bpixels),
        egui::TextureOptions::LINEAR,
    );
    Some((front, Some(blur)))
}

/// Lado mayor al que se reducen los fotogramas de un fondo animado: se ven a
/// baja opacidad y así no ocupan cientos de megas de memoria.
const ANIMATED_MAX_SIDE: f32 = 560.0;
/// Fotogramas máximos que se guardan de un GIF.
const ANIMATED_MAX_FRAMES: usize = 140;
/// Presupuesto de memoria para los fotogramas de un GIF (unos 96 MB).
const ANIMATED_MAX_BYTES: usize = 96 * 1024 * 1024;
/// Duración máxima de un fondo animado o de vídeo, en segundos.
const ANIMATED_MAX_SECS: f32 = 10.0;

/// Un fotograma de un fondo animado y lo que dura en pantalla.
struct BgFrame {
    image: egui::ColorImage,
    hold: f32,
}

/// Fondo animado de un GIF: los fotogramas viven en memoria y se suben de uno
/// en uno a una única textura.
pub(crate) struct GifBackground {
    frames: Vec<BgFrame>,
    texture: egui::TextureHandle,
    started: Instant,
    total: f32,
    current: usize,
}

impl GifBackground {
    /// Elige el fotograma que toca según el tiempo transcurrido.
    fn tick(&mut self, reduce_motion: bool) {
        let index = if reduce_motion || self.frames.len() <= 1 {
            0
        } else {
            let elapsed = self.started.elapsed().as_secs_f32() % self.total.max(0.01);
            let mut acc = 0.0;
            let mut chosen = self.frames.len() - 1;
            for (i, frame) in self.frames.iter().enumerate() {
                acc += frame.hold;
                if elapsed < acc {
                    chosen = i;
                    break;
                }
            }
            chosen
        };
        if index != self.current {
            self.current = index;
            self.texture
                .set(self.frames[index].image.clone(), egui::TextureOptions::LINEAR);
        }
    }

    /// Tiempo hasta el siguiente fotograma (para pedir un repintado a tiempo).
    fn next_in(&self, reduce_motion: bool) -> f32 {
        if reduce_motion || self.frames.len() <= 1 {
            return 0.5;
        }
        let elapsed = self.started.elapsed().as_secs_f32() % self.total.max(0.01);
        let mut acc = 0.0;
        for frame in &self.frames {
            acc += frame.hold;
            if elapsed < acc {
                return (acc - elapsed).clamp(0.01, 0.5);
            }
        }
        0.05
    }
}

/// Fondo de vídeo: ffmpeg decodifica el archivo en segundo plano y entrega los
/// fotogramas ya en RGBA; aquí solo se guarda el último.
pub(crate) struct VideoBackground {
    frames: std::sync::mpsc::Receiver<egui::ColorImage>,
    texture: egui::TextureHandle,
}

/// Formatos de vídeo aceptados como fondo.
fn is_video_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("mp4" | "m4v" | "webm" | "mkv" | "mov" | "avi")
    )
}

fn is_gif_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("gif"))
        .unwrap_or(false)
}

/// Decodifica un GIF completo, reduciendo tamaño y duración para que quepa en
/// memoria.
fn load_gif(ctx: &egui::Context, path: &Path) -> Option<GifBackground> {
    use image::AnimationDecoder;
    let file = std::fs::File::open(path).ok()?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)).ok()?;
    let mut frames = Vec::new();
    let mut target: Option<(u32, u32)> = None;
    let mut elapsed = 0.0f32;
    for frame in decoder.into_frames() {
        let Ok(frame) = frame else { break };
        let (num, den) = frame.delay().numer_denom_ms();
        let hold = if den == 0 {
            0.1
        } else {
            (num as f32 / den as f32 / 1000.0).clamp(0.02, 0.5)
        };
        if !frames.is_empty() && elapsed + hold > ANIMATED_MAX_SECS {
            break;
        }
        let buffer = frame.into_buffer();
        let (width, height) = *target.get_or_insert_with(|| {
            let side = buffer.width().max(buffer.height()) as f32;
            let scale = (ANIMATED_MAX_SIDE / side).min(1.0);
            (
                ((buffer.width() as f32 * scale) as u32).max(1),
                ((buffer.height() as f32 * scale) as u32).max(1),
            )
        });
        let resized = if buffer.dimensions() == (width, height) {
            buffer
        } else {
            image::imageops::resize(&buffer, width, height, image::imageops::FilterType::Triangle)
        };
        // Además del tope de fotogramas, limita los píxeles totales: un GIF
        // cuadrado de 560 px guardaba hasta ~175 MB.
        let frame_bytes = width as usize * height as usize * 4;
        let frame_cap = (ANIMATED_MAX_BYTES / frame_bytes.max(1)).clamp(1, ANIMATED_MAX_FRAMES);
        if frames.len() >= frame_cap {
            break;
        }
        frames.push(BgFrame {
            image: egui::ColorImage::from_rgba_unmultiplied(
                [width as usize, height as usize],
                resized.as_raw(),
            ),
            hold,
        });
        elapsed += hold;
    }
    if frames.is_empty() {
        return None;
    }
    let total = frames.iter().map(|frame| frame.hold).sum::<f32>().max(0.05);
    let texture = ctx.load_texture(
        "fondo-gif",
        frames[0].image.clone(),
        egui::TextureOptions::LINEAR,
    );
    Some(GifBackground {
        frames,
        texture,
        started: Instant::now(),
        total,
        current: 0,
    })
}

/// Crea un comando sin ventana de consola en Windows.
fn quiet_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Comando de ffmpeg/ffprobe: usa la copia que instala APOLO en Windows y, si
/// no está, la del `PATH`.
fn media_command(name: &str) -> std::process::Command {
    #[cfg(windows)]
    if let Some(dir) = super::yt::ffmpeg_dir() {
        let candidate = dir.join(format!("{name}.exe"));
        if candidate.is_file() {
            return quiet_command(candidate);
        }
    }
    quiet_command(name)
}

/// Descarta un archivo de vídeo que no se puede usar como fondo. Devuelve el
/// motivo para enseñarlo en la barra de estado.
fn probe_video(path: &Path, max_secs: f32) -> Result<(u32, u32), String> {
    let output = media_command("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height:format=duration",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| {
            String::from(crate::i18n::tr("Los fondos de vídeo necesitan ffmpeg instalado en el sistema."))
        })?;
    if !output.status.success() {
        return Err(String::from(crate::i18n::tr("No se pudo leer ese vídeo.")));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut width = 0u32;
    let mut height = 0u32;
    let mut duration = 0f32;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("width=") {
            width = value.trim().parse().unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("height=") {
            height = value.trim().parse().unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("duration=") {
            duration = value.trim().parse().unwrap_or(0.0);
        }
    }
    if width == 0 || height == 0 {
        return Err(String::from(crate::i18n::tr("Ese archivo no tiene imagen de vídeo.")));
    }
    if duration > max_secs + 0.5 {
        return Err(crate::i18n::trf(
            "El vídeo dura {} s; el máximo para un fondo es {} s.",
            &[
                crate::i18n::Arg::Pos(&format!("{:.0}", duration)),
                crate::i18n::Arg::Pos(&format!("{:.0}", max_secs)),
            ],
        ));
    }
    Ok((width, height))
}

/// Lanza ffmpeg y entrega los fotogramas del vídeo por un canal acotado, en
/// bucle. El hilo termina solo cuando se suelta el receptor.
fn spawn_video_frames(
    path: PathBuf,
    width: usize,
    height: usize,
) -> std::sync::mpsc::Receiver<egui::ColorImage> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<egui::ColorImage>(2);
    std::thread::spawn(move || {
        let frame_len = width * height * 4;
        let mut buffer = vec![0u8; frame_len];
        loop {
            let filter = format!("scale={width}:{height},fps=24");
            let spawned = media_command("ffmpeg")
                .arg("-v")
                .arg("error")
                .arg("-nostdin")
                .arg("-i")
                .arg(&path)
                .args(["-an", "-t", "10", "-vf"])
                .arg(filter)
                .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = spawned else { return };
            let Some(mut stdout) = child.stdout.take() else {
                let _ = child.kill();
                return;
            };
            let mut produced = false;
            loop {
                if stdout.read_exact(&mut buffer).is_err() {
                    break;
                }
                produced = true;
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &buffer);
                if tx.send(image).is_err() {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
            }
            let _ = child.wait();
            if !produced {
                return;
            }
        }
    });
    rx
}

/// Abre un vídeo corto como fondo: ffmpeg decodifica y aquí se espera el primer
/// fotograma para confirmar que se puede reproducir.
fn load_video(ctx: &egui::Context, path: &Path) -> Result<VideoBackground, String> {
    let (source_w, source_h) = probe_video(path, ANIMATED_MAX_SECS)?;
    let side = source_w.max(source_h) as f32;
    let scale = (ANIMATED_MAX_SIDE / side).min(1.0);
    let even = |value: f32| ((value.round() as u32).max(2) / 2) * 2;
    let width = even(source_w as f32 * scale) as usize;
    let height = even(source_h as f32 * scale) as usize;
    let frames = spawn_video_frames(path.to_path_buf(), width, height);
    let first = frames.recv_timeout(Duration::from_secs(4)).map_err(|_| {
        String::from(crate::i18n::tr("ffmpeg no pudo decodificar ese vídeo."))
    })?;
    let texture = ctx.load_texture("fondo-video", first, egui::TextureOptions::LINEAR);
    Ok(VideoBackground { frames, texture })
}

/// Pinta una textura cubriendo todo `rect` sin deformarla: escala hasta cubrir
/// y recorta lo que sobra por los lados con las coordenadas de textura.
fn paint_cover(
    painter: &egui::Painter,
    texture: egui::TextureId,
    texture_size: Vec2,
    rect: Rect,
    tint: Color32,
) {
    if texture_size.x < 1.0 || texture_size.y < 1.0 || rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let scale = (rect.width() / texture_size.x).max(rect.height() / texture_size.y);
    let covered = texture_size * scale;
    let visible = Vec2::new(
        (rect.width() / covered.x).clamp(0.0, 1.0),
        (rect.height() / covered.y).clamp(0.0, 1.0),
    );
    let uv = Rect::from_min_max(
        egui::pos2((1.0 - visible.x) * 0.5, (1.0 - visible.y) * 0.5),
        egui::pos2((1.0 + visible.x) * 0.5, (1.0 + visible.y) * 0.5),
    );
    painter.image(texture, rect, uv, tint);
}

/// Qué hacer al pulsar una fila de la lista.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowTarget {
    Library(usize),
    Queue(usize),
    Playlist(usize, usize),
    Yt(usize),
}

/// Una fila de la lista de pistas, ya preparada para dibujar.
#[derive(Clone)]
pub(crate) struct TrackRow {
    title: String,
    artist: String,
    album: String,
    secs: f64,
    thumb: Option<egui::TextureId>,
    seed: u64,
    lib_idx: Option<usize>,
    target: RowTarget,
    /// Posición en la cola, si la fila pertenece a la cola editable.
    queue_pos: Option<usize>,
    /// Acción del botón de papelera de la fila (quitar de biblioteca o playlist).
    remove: Option<Action>,
}

/// Nombre del grupo para las pistas sin álbum.
fn sin_album() -> &'static str {
    crate::i18n::tr("Sin álbum")
}

/// Álbum visible de una pista (o el marcador de «sin álbum»).
fn album_label(entry: &super::LibraryEntry) -> String {
    let value = entry.album.trim();
    if value.is_empty() {
        String::from(sin_album())
    } else {
        value.to_string()
    }
}

// ---------------------------------------------------------------------------
// Utilidades de dibujo
// ---------------------------------------------------------------------------

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Degradado vertical entre dos colores, en franjas horizontales.
fn paint_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    const STRIPS: usize = 48;
    for strip in 0..STRIPS {
        let t0 = strip as f32 / STRIPS as f32;
        let t1 = (strip + 1) as f32 / STRIPS as f32;
        let y0 = rect.top() + rect.height() * t0;
        let y1 = rect.top() + rect.height() * t1;
        painter.rect_filled(
            Rect::from_min_max(egui::pos2(rect.left(), y0), egui::pos2(rect.right(), y1 + 1.0)),
            0.0,
            lerp_color(top, bottom, (t0 + t1) * 0.5),
        );
    }
}

/// Perímetro de un rectángulo redondeado, en orden.
fn rounded_perimeter(rect: Rect, radius: f32) -> Vec<egui::Pos2> {
    let r = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let mut points = Vec::new();
    let corners = [
        (rect.right() - r, rect.bottom() - r, 0.0_f32),
        (rect.left() + r, rect.bottom() - r, 90.0),
        (rect.left() + r, rect.top() + r, 180.0),
        (rect.right() - r, rect.top() + r, 270.0),
    ];
    for (cx, cy, start) in corners {
        for step in 0..=10 {
            let angle = (start + 9.0 * step as f32).to_radians();
            points.push(egui::pos2(
                cx + r * angle.cos(),
                cy + r * angle.sin(),
            ));
        }
    }
    points
}

/// Rectángulo redondeado con degradado vertical.
fn gradient_block(
    painter: &egui::Painter,
    rect: Rect,
    top: Color32,
    bottom: Color32,
    radius: f32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }

    // La malla no tiene antialiasing: se pinta una base redondeada suave y el
    // degradado queda 1 px dentro, así los bordes curvos no se ven dentados.
    painter.rect_filled(rect, radius, lerp_color(top, bottom, 0.4));
    let inner = rect.shrink(1.0);
    if inner.width() < 2.0 || inner.height() < 2.0 {
        return;
    }

    let points = rounded_perimeter(inner, (radius - 1.0).max(1.0));
    if points.len() < 3 {
        return;
    }
    let color_at = |y: f32| lerp_color(top, bottom, (y - inner.top()) / inner.height());
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(inner.center(), color_at(inner.center().y));
    for point in &points {
        mesh.colored_vertex(*point, color_at(point.y));
    }
    let count = points.len() as u32;
    for i in 0..count {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % count);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Semilla estable a partir de una ruta (para los degradados de portada).
fn path_seed(path: &Path) -> u64 {
    let mut hash = 1469_5983_9346_6560_3u64;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(1_099_511_628_211);
    }
    hash
}

fn text_seed(text: &str) -> u64 {
    let mut hash = 1469_5983_9346_6560_3u64;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(1_099_511_628_211);
    }
    hash
}

/// Color de las portadas sin imagen: un bloque calmado del propio tema.
///
/// Antes era un pastel de matiz aleatoria que chocaba con el acento (un rosa
/// salmón en una interfaz violeta). Ahora sale del respaldo del tema teñido
/// con el acento, con una variación mínima por pista para no ver todos los
/// huecos idénticos.
fn cover_color(seed: u64, theme: &CustomTheme) -> Color32 {
    let step = 0.07 + (seed % 5) as f32 * 0.025;
    lerp_color(theme.cover_fallback, theme.accent, step)
}

/// Color legible encima del acento (texto de botones rellenos).
fn on_accent(theme: &CustomTheme) -> Color32 {
    ink_on(theme.accent)
}

fn draw_cover(
    painter: &egui::Painter,
    rect: Rect,
    thumb: Option<egui::TextureId>,
    seed: u64,
    radius: f32,
    theme: &CustomTheme,
) {
    match thumb {
        Some(id) => {
            painter.image(
                id,
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            // Color plano redondeado: el rect_filled sí tiene bordes suaves.
            painter.rect_filled(rect, radius, cover_color(seed, theme));
            let icon_rect =
                Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.38));
            // La nota sigue al texto del tema: en claro, el blanco desaparecía.
            paint_icon(
                painter,
                icon_rect,
                Icon::MusicNote,
                Color32::from_rgba_unmultiplied(
                    theme.text.r(),
                    theme.text.g(),
                    theme.text.b(),
                    150,
                ),
            );
        }
    }
}

/// Rótulo de la cabecera en forma de cápsula con un punto de acento.
fn hero_kicker(ui: &mut egui::Ui, text: &str, theme: &CustomTheme) {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        FontId::proportional(9.5),
        theme.accent,
    );
    let size = Vec2::new(galley.size().x + 28.0, 21.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 10.5, theme.accent.gamma_multiply(0.16));
    painter.rect_stroke(
        rect,
        10.5,
        egui::Stroke::new(1.0_f32, theme.accent.gamma_multiply(0.28)),
        egui::StrokeKind::Inside,
    );
    painter.circle_filled(
        egui::pos2(rect.left() + 11.0, rect.center().y),
        2.4,
        theme.accent,
    );
    painter.galley(
        egui::pos2(rect.left() + 19.0, rect.center().y - galley.size().y * 0.5),
        galley,
        theme.accent,
    );
}

/// Datos de la cabecera (canciones, artistas…), cada uno en su cápsula.
fn hero_chips(ui: &mut egui::Ui, segments: &[&str], theme: &CustomTheme) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for text in segments {
            let galley = ui.painter().layout_no_wrap(
                text.trim().to_string(),
                FontId::proportional(10.0),
                theme.text_secondary,
            );
            let size = Vec2::new(galley.size().x + 18.0, 21.0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 10.5, theme.text.gamma_multiply(0.07));
            painter.rect_stroke(
                rect,
                10.5,
                egui::Stroke::new(1.0_f32, theme.text.gamma_multiply(0.06)),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                egui::pos2(rect.left() + 9.0, rect.center().y - galley.size().y * 0.5),
                galley,
                theme.text_secondary,
            );
        }
    });
}

/// Relleno lateral de las píldoras del hero y hueco entre icono y rótulo.
const PILL_PADDING: f32 = 14.0;
const PILL_GAP: f32 = 8.0;
/// Tamaño de icono compartido por las acciones del hero.
const PILL_ICON: f32 = 16.0;

/// Ancho que ocupa una píldora del hero con su rótulo, usando el mismo reparto
/// que `hero_pill`. Sirve para saber si las dos acciones caben en una fila.
fn hero_pill_width(ui: &egui::Ui, label: &str, icon_size: f32) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(11.5),
        Color32::WHITE,
    );
    PILL_PADDING + icon_size + PILL_GAP + galley.size().x + PILL_PADDING
}

/// Alto de una línea de texto con ese tamaño de fuente.
fn hero_line_height(ui: &egui::Ui, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap("Ay".to_string(), FontId::proportional(size), Color32::WHITE)
        .size()
        .y
}

/// Alto que necesita la columna de texto del hero (rótulo, título, datos y
/// acciones) para un ancho de columna dado. Se mide en lugar de reservar un
/// hueco fijo: en ventanas estrechas ese hueco dejaba decenas de píxeles
/// vacíos al fondo de la tarjeta.
fn hero_content_height(
    ui: &egui::Ui,
    subtitle: &str,
    compact: bool,
    column: f32,
    gap_small: f32,
    gap_large: f32,
) -> f32 {
    let title_size = if compact { 24.0 } else { 32.0 };
    let title = hero_line_height(ui, title_size);
    let mut height = 21.0 + gap_small + title + gap_small;

    let segments: Vec<&str> = subtitle
        .split(" · ")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if segments.len() >= 2 {
        // Cápsulas de 21 px de alto, separadas 6 px y con salto de línea.
        let mut rows = 1.0;
        let mut x = 0.0;
        for text in &segments {
            let width = ui
                .painter()
                .layout_no_wrap(text.to_string(), FontId::proportional(10.0), Color32::WHITE)
                .size()
                .x
                + 18.0;
            let next = if x > 0.0 { x + 6.0 + width } else { width };
            // 16 px de holgura: la fila de cápsulas dispone de algo menos de
            // ancho que el calculado (márgenes internos del panel).
            if x > 0.0 && next > column - 16.0 {
                rows += 1.0;
                x = width;
            } else {
                x = next;
            }
        }
        height += rows * 21.0 + (rows - 1.0) * 6.0;
    } else {
        height += hero_line_height(ui, 11.0);
    }
    height += gap_large;

    // Píldoras de 33 px que se envuelven con la separación del propio panel.
    let pills = hero_pill_width(ui, crate::i18n::tr("Reproducir"), PILL_ICON)
        + 8.0
        + hero_pill_width(ui, crate::i18n::tr("Aleatorio"), PILL_ICON);
    let pill_rows = if pills <= column { 1.0 } else { 2.0 };
    height += pill_rows * 33.0 + (pill_rows - 1.0) * ui.spacing().item_spacing.y;
    height
}

/// Botón de la cabecera con forma de píldora (icono + texto).
fn hero_pill(
    ui: &mut egui::Ui,
    label: &str,
    icon: Icon,
    accent: Color32,
    ink: Color32,
    filled: bool,
    enabled: bool,
    icon_size: f32,
) -> egui::Response {
    // El color del texto se fija al maquetarlo: para una píldora delineada es
    // el acento, no la tinta de relleno (antes el rótulo salía casi invisible).
    let text_color = if filled {
        if enabled {
            ink
        } else {
            ink.gamma_multiply(0.55)
        }
    } else {
        accent
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(11.5),
        text_color,
    );
    // Reparto simétrico: el icono ocupa su hueco y el texto va detrás con una
    // separación fija, así el rótulo no queda pegado al dibujo (antes el
    // hueco dependía del tamaño del icono y «Aleatorio» salía apiñado).
    let padding = PILL_PADDING;
    let gap = PILL_GAP;
    let width = padding + icon_size + gap + galley.size().x + padding;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 33.0), Sense::click());
    let response = response.a11y(label);
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.12));
    // El foco va por fuera de la píldora: su relleno es opaco.
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            19.0,
            egui::Stroke::new(2.0_f32, accent),
            egui::StrokeKind::Middle,
        );
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if filled {
            if enabled {
                // Halo que crece al pasar el ratón, como en el botón redondo.
                painter.rect_filled(
                    rect.expand(3.0),
                    19.5,
                    accent.gamma_multiply(0.10 + 0.12 * hover),
                );
                painter.rect_filled(rect, 16.5, super::tint(accent, 0.06 * hover));
            } else {
                painter.rect_filled(rect, 16.5, accent.gamma_multiply(0.35));
            }
        } else {
            let line = if enabled {
                accent.gamma_multiply(0.45 + 0.35 * hover)
            } else {
                accent.gamma_multiply(0.22)
            };
            painter.rect_filled(rect, 16.5, accent.gamma_multiply(0.06 * hover));
            painter.rect_stroke(
                rect,
                16.5,
                egui::Stroke::new(1.0_f32, line),
                egui::StrokeKind::Inside,
            );
        }

        let tint_color = text_color;
        paint_icon(
            painter,
            Rect::from_center_size(
                egui::pos2(rect.left() + padding + icon_size * 0.5, rect.center().y),
                Vec2::splat(icon_size),
            ),
            icon,
            tint_color,
        );
        painter.galley(
            egui::pos2(
                rect.left() + padding + icon_size + gap,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            tint_color,
        );
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Onda decorativa del lateral derecho de la cabecera.
fn hero_wave(painter: &egui::Painter, rect: Rect, seed: u64, accent: Color32, light: bool) {
    let bars = 30.0;
    let step = 7.0;
    let total = bars * step;
    let x0 = rect.right() - 30.0 - total;
    if x0 < rect.left() + 260.0 {
        return;
    }

    // Halo suave detrás de la onda, para que no quede pegada al borde.
    painter.circle_filled(
        egui::pos2(rect.right() - 110.0, rect.center().y),
        rect.height() * 0.62,
        accent.gamma_multiply(if light { 0.10 } else { 0.07 }),
    );

    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    for i in 0..bars as usize {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let noise = (state >> 33) as f32 / (u32::MAX >> 1) as f32;
        // Envolvente en campana: la onda respira hacia el centro de la barra.
        let t = i as f32 / (bars - 1.0);
        let envelope = (t * std::f32::consts::PI).sin();
        let height = 6.0 + (14.0 + noise * 34.0) * envelope;
        let x = x0 + i as f32 * step;
        // En claro el fondo ya es casi blanco: la onda necesita algo más de
        // cuerpo para no desaparecer.
        let alpha = if light {
            0.10 + 0.26 * envelope
        } else {
            0.06 + 0.20 * envelope
        };
        painter.rect_filled(
            Rect::from_center_size(egui::pos2(x, rect.center().y), Vec2::new(3.0, height)),
            1.5,
            with_alpha(accent, alpha),
        );
    }
}

/// Color con transparencia explícita, para las animaciones de entrada.
fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (alpha.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

/// Curva de salida suave para las animaciones.
fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Tiempo escuchado en formato corto: «12 min», «3 h 05 min».
/// «1 canción» / «4 canciones» y similares. Sin esto salían subtítulos
/// como «1 artistas» o «1 reproducciones».
fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        crate::i18n::trf("1 {one}", &[crate::i18n::Arg::Named("one", &(one))])
    } else {
        crate::i18n::trf("{n} {many}", &[crate::i18n::Arg::Named("n", &(n)), crate::i18n::Arg::Named("many", &(many))])
    }
}

fn fmt_listen(secs: u64) -> String {
    let minutes = secs / 60;
    if minutes < 60 {
        crate::i18n::trf("{minutes} min", &[crate::i18n::Arg::Named("minutes", &(minutes))])
    } else {
        crate::i18n::trf(
            "{} h {} min",
            &[
                crate::i18n::Arg::Pos(&(minutes / 60)),
                crate::i18n::Arg::Pos(&format!("{:02}", minutes % 60)),
            ],
        )
    }
}

/// «hace un momento», «hace 5 min», «hace 2 h» o «hace 3 días».
fn ago_label(stamp: i64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(stamp);
    let diff = (now - stamp).max(0);
    if diff < 60 {
        String::from(crate::i18n::tr("hace un momento"))
    } else if diff < 3_600 {
        crate::i18n::trf("hace {} min", &[crate::i18n::Arg::Pos(&(diff / 60))])
    } else if diff < 86_400 {
        crate::i18n::trf("hace {} h", &[crate::i18n::Arg::Pos(&(diff / 3_600))])
    } else {
        crate::i18n::trf("hace {} días", &[crate::i18n::Arg::Pos(&(diff / 86_400))])
    }
}

/// Pista compacta para las tarjetas de Inicio.
struct MiniTrack {
    title: String,
    artist: String,
    secs: f64,
    thumb: Option<egui::TextureId>,
    seed: u64,
    action: Action,
}

/// Fila compacta de 34 px: portada, título, artista y duración.
fn mini_track_row(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    row: &MiniTrack,
    actions: &mut Vec<Action>,
) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    let response = response.a11y(format!("{} — {}", row.title, row.artist));
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.10));
    focus_ring(ui, rect, &response, theme.accent, 8.0);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if hover > 0.01 {
            painter.rect_filled(
                rect,
                8.0,
                theme.card_background.gamma_multiply(0.65 * hover),
            );
        }
        let cover = Rect::from_center_size(
            egui::pos2(rect.left() + 15.0, rect.center().y),
            Vec2::splat(26.0),
        );
        draw_cover(painter, cover, row.thumb, row.seed, 7.0, theme);

        let text_left = rect.left() + 34.0;
        let duration_right = rect.right() - 4.0;
        painter.text(
            egui::pos2(duration_right, rect.center().y),
            Align2::RIGHT_CENTER,
            fmt_time(row.secs),
            FontId::proportional(8.5),
            theme.text_secondary,
        );
        let clipped = painter.with_clip_rect(Rect::from_min_max(
            egui::pos2(text_left, rect.top()),
            egui::pos2(duration_right - 34.0, rect.bottom()),
        ));
        clipped.text(
            egui::pos2(text_left, rect.center().y - 6.0),
            Align2::LEFT_CENTER,
            &row.title,
            FontId::proportional(10.5),
            theme.text,
        );
        clipped.text(
            egui::pos2(text_left, rect.center().y + 7.0),
            Align2::LEFT_CENTER,
            &row.artist,
            FontId::proportional(8.5),
            theme.text_secondary,
        );
    }

    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        actions.push(row.action.clone());
    }
}

/// Fila con icono circular: playlists y artistas.
fn icon_row(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    icon: Icon,
    title: &str,
    subtitle: &str,
    action: Action,
    actions: &mut Vec<Action>,
) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    let response = response.a11y(if subtitle.is_empty() {
        title.to_string()
    } else {
        crate::i18n::trf("{title}, {subtitle}", &[crate::i18n::Arg::Named("title", &(title)), crate::i18n::Arg::Named("subtitle", &(subtitle))])
    });
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.10));
    focus_ring(ui, rect, &response, theme.accent, 8.0);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if hover > 0.01 {
            painter.rect_filled(
                rect,
                8.0,
                theme.card_background.gamma_multiply(0.65 * hover),
            );
        }
        let center = egui::pos2(rect.left() + 16.0, rect.center().y);
        painter.circle_filled(center, 13.0, theme.accent.gamma_multiply(0.14));
        paint_icon(
            painter,
            Rect::from_center_size(center, Vec2::splat(13.0)),
            icon,
            theme.accent,
        );
        let clipped = painter.with_clip_rect(Rect::from_min_max(
            egui::pos2(rect.left() + 36.0, rect.top()),
            egui::pos2(rect.right(), rect.bottom()),
        ));
        clipped.text(
            egui::pos2(rect.left() + 36.0, rect.center().y - 6.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(10.5),
            theme.text,
        );
        clipped.text(
            egui::pos2(rect.left() + 36.0, rect.center().y + 7.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(8.5),
            theme.text_secondary,
        );
    }

    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        actions.push(action);
    }
}

/// Portada pequeña con el nombre del álbum al lado.
fn album_tile(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    width: f32,
    name: &str,
    thumb: Option<egui::TextureId>,
    seed: u64,
    actions: &mut Vec<Action>,
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 62.0), Sense::click());
    let response = response.a11y(crate::i18n::trf("Álbum {name}", &[crate::i18n::Arg::Named("name", &(name))]));
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.10));
    focus_ring(ui, rect, &response, theme.accent, 9.0);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if hover > 0.01 {
            painter.rect_filled(
                rect,
                9.0,
                theme.card_background.gamma_multiply(0.65 * hover),
            );
        }
        let cover = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::splat(54.0));
        draw_cover(painter, cover, thumb, seed, 9.0, theme);
        let clipped = painter.with_clip_rect(Rect::from_min_max(
            egui::pos2(cover.right() + 8.0, rect.top()),
            egui::pos2(rect.right(), rect.bottom()),
        ));
        clipped.text(
            egui::pos2(cover.right() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(10.0),
            theme.text,
        );
    }

    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        actions.push(Action::SetView(View::Album(name.to_string())));
    }
}

/// Número grande con su etiqueta, para el widget de estadísticas.
fn stat_block(ui: &mut egui::Ui, theme: &CustomTheme, value: &str, label: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 74.0), Sense::hover());
    let painter = ui.painter();
    painter.text(
        egui::pos2(rect.center().x, rect.top() + 24.0),
        Align2::CENTER_CENTER,
        value,
        FontId::proportional(23.0),
        theme.accent,
    );
    painter.text(
        egui::pos2(rect.center().x, rect.top() + 50.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(8.5),
        theme.text_secondary,
    );
}

/// Fila de navegación del panel lateral.
fn nav_row(ui: &mut egui::Ui, icon: Icon, label: &str, active: bool, theme: &CustomTheme) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let response = response.a11y_selected(label, active);
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.12));
    focus_ring(ui, rect, &response, theme.accent, 9.0);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active {
            painter.rect_filled(rect, 9.0, theme.accent.gamma_multiply(0.20));
        } else if hover > 0.01 {
            painter.rect_filled(
                rect,
                9.0,
                theme.card_background.gamma_multiply(0.9 * hover),
            );
        }
        let color = if active {
            theme.accent
        } else if response.hovered() {
            theme.text
        } else {
            theme.text_secondary
        };
        let icon_rect = Rect::from_center_size(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            Vec2::splat(15.0),
        );
        paint_icon(painter, icon_rect, icon, color);
        painter.text(
            egui::pos2(rect.left() + 32.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            color,
        );
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Barra fina interactiva (progreso y volumen). Devuelve la fracción pulsada.
/// Barra deslizante. Con `live` aplica el valor mientras se arrastra (volumen);
/// sin él solo lo aplica al soltar (progreso), para no reiniciar el audio en
/// cada píxel del arrastre.
fn seek_bar(
    ui: &mut egui::Ui,
    fraction: f32,
    width: f32,
    theme: &CustomTheme,
    live: bool,
    label: &str,
) -> Option<f32> {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click_and_drag());
    let response = response.a11y_slider(label, fraction as f64);
    focus_ring(ui, rect, &response, theme.accent, 4.0);
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 6.0));
    let hover = ui.ctx().animate_bool_with_time(
        response.id,
        response.hovered() || response.dragged(),
        motion(ui, 0.12),
    );
    let pointer = response.interact_pointer_pos().map(|pos| {
        ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0)
    });
    // Mientras se arrastra, el relleno y el tirador siguen al ratón aunque la
    // pista real todavía no haya saltado.
    let shown = if response.dragged() {
        pointer.unwrap_or(fraction)
    } else {
        fraction
    };

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(track, 3.0, theme.text_secondary.gamma_multiply(0.28));
        let filled = track.width() * shown.clamp(0.0, 1.0);
        if filled > 0.5 {
            painter.rect_filled(
                Rect::from_min_size(track.min, Vec2::new(filled, track.height())),
                3.0,
                theme.accent,
            );
        }
        painter.circle_filled(
            egui::pos2(track.left() + filled, track.center().y),
            5.0 + 2.0 * hover,
            theme.text,
        );
    }

    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if live {
        if response.clicked() || response.dragged() {
            return pointer;
        }
    } else if response.clicked() || response.drag_stopped() {
        return pointer;
    }
    None
}

/// Mini ecualizador para la pista que está sonando.
fn mini_equalizer(painter: &egui::Painter, rect: Rect, color: Color32, time: f32) {
    let bars = 3;
    let gap = 2.0;
    let width = (rect.width() - gap * (bars - 1) as f32) / bars as f32;
    for i in 0..bars {
        let level = 0.30 + 0.70 * (0.5 + 0.5 * (time * 5.0 + i as f32 * 1.1).sin());
        let height = rect.height() * level.clamp(0.2, 1.0);
        let x = rect.left() + i as f32 * (width + gap);
        painter.rect_filled(
            Rect::from_min_max(
                egui::pos2(x, rect.bottom() - height),
                egui::pos2(x + width, rect.bottom()),
            ),
            width * 0.5,
            color,
        );
    }
}

// ---------------------------------------------------------------------------
// Interfaz
// ---------------------------------------------------------------------------

impl App {
    pub(crate) fn ui_shell(&mut self, ctx: &egui::Context) -> Vec<Action> {
        let mut actions = Vec::new();
        self.ensure_thumbs(ctx);
        if self.now_playing {
            // Vista «Ahora suena»: sin barra superior ni panel lateral; la
            // barra de reproducción sigue abajo con controles y progreso.
            self.ui_player_bar(ctx, &mut actions);
            self.ui_now_playing(ctx, &mut actions);
        } else {
            self.ui_top_bar(ctx, &mut actions);
            // La barra de reproducción va antes que el panel lateral para ocupar
            // todo el ancho de la ventana, como en el diseño de referencia.
            self.ui_player_bar(ctx, &mut actions);
            self.ui_sidebar(ctx, &mut actions);
            self.ui_content(ctx, &mut actions);
        }
        self.ui_audio_window(ctx);
        self.ui_appearance_window(ctx, &mut actions);
        self.ui_shortcuts_window(ctx);
        self.ui_lyrics_window(ctx);
        self.ui_tag_editor_window(ctx, &mut actions);
        self.ui_sleep_window(ctx, &mut actions);
        self.ui_confirm_window(ctx, &mut actions);
        actions
    }

    /// Decodifica en segundo plano las miniaturas de portada y las carga en la
    /// UI cuando están listas, sin bloquear el hilo de la interfaz.
    fn ensure_thumbs(&mut self, ctx: &egui::Context) {
        // Recoge los resultados ya decodificados por el hilo en segundo plano.
        let mut received = false;
        if let Some(rx) = self.thumb_rx.as_ref() {
            while let Ok((path, decoded)) = rx.try_recv() {
                let texture = decoded.and_then(|(width, height, rgba)| {
                    if width == 0 || height == 0 {
                        return None;
                    }
                    Some(ctx.load_texture(
                        format!("thumb:{}", path.display()),
                        egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba),
                        egui::TextureOptions::LINEAR,
                    ))
                });
                self.thumbs.insert(path, texture);
                received = true;
            }
            // El canal se cierra cuando el hilo termina toda la cola.
            if let Err(std::sync::mpsc::TryRecvError::Disconnected) = rx.try_recv() {
                self.thumb_rx = None;
                self.thumb_decoding = false;
            }
        }
        if received {
            // Las filas cacheadas guardan TextureId; hay que reconstruirlas.
            self.library_rows_cache = None;
            ctx.request_repaint();
        }

        if self.thumb_decoding {
            ctx.request_repaint();
            return;
        }

        let pending: Vec<(std::path::PathBuf, Vec<u8>)> = self
            .st
            .library
            .iter()
            .filter(|entry| entry.cover.is_some() && !self.thumbs.contains_key(&entry.path))
            .map(|entry| (entry.path.clone(), entry.cover.clone().unwrap_or_default()))
            .collect();

        if pending.is_empty() {
            return;
        }

        let (tx, rx) = std::sync::mpsc::channel();
        self.thumb_rx = Some(rx);
        self.thumb_decoding = true;

        std::thread::spawn(move || {
            for (path, bytes) in pending {
                let decoded = image::load_from_memory(&bytes).ok().map(|image| {
                    let thumb = image.resize_to_fill(128, 128, image::imageops::FilterType::Lanczos3);
                    let rgba = thumb.to_rgba8();
                    (
                        rgba.width() as usize,
                        rgba.height() as usize,
                        rgba.into_raw(),
                    )
                });
                if tx.send((path, decoded)).is_err() {
                    break;
                }
            }
        });
    }

    // -- Barra superior ------------------------------------------------------

    fn ui_top_bar(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        egui::TopBottomPanel::top("apolo_top")
            .exact_height(58.0)
            .frame(
                egui::Frame::new()
                    .fill(self.theme.surface)
                    .inner_margin(egui::Margin::symmetric(16, 11)),
            )
            .show(ctx, |ui| {
                let width = ui.available_width();
                let (row, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());

                let brand_rect =
                    Rect::from_min_size(row.min, Vec2::new(190.0, row.height()));
                let theme_rect = Rect::from_min_size(
                    egui::pos2(row.right() - 74.0, row.top() + 2.0),
                    Vec2::new(74.0, 30.0),
                );
                let search_width = (width * 0.40).clamp(190.0, 420.0);
                let search_rect = Rect::from_center_size(
                    egui::pos2(row.center().x, row.center().y),
                    Vec2::new(search_width, 32.0),
                );

                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(brand_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.label(RichText::new("APOLO").size(15.0).strong());
                        ui.label(
                            RichText::new(crate::i18n::trf("{APP_VERSION} · {APP_CODENAME}", &[crate::i18n::Arg::Named("APP_VERSION", &(APP_VERSION)), crate::i18n::Arg::Named("APP_CODENAME", &(APP_CODENAME))]))
                                .size(9.5)
                                .color(self.theme.text_secondary),
                        );
                    },
                );

                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(search_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |ui| {
                        egui::Frame::new()
                            .fill(self.theme.background)
                            .corner_radius(egui::CornerRadius::same(15))
                            .inner_margin(egui::Margin::symmetric(11, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (rect, _) = ui
                                        .allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        rect,
                                        Icon::Search,
                                        self.theme.text_secondary,
                                    );
                                    let search_id = egui::Id::new("apolo_search");
                                    if self.focus_search {
                                        ui.memory_mut(|memory| memory.request_focus(search_id));
                                        self.focus_search = false;
                                    }
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.filter)
                                            .id(search_id)
                                            .hint_text(crate::i18n::tr("Buscar en tu música…"))
                                            .desired_width((search_width - 66.0).max(80.0))
                                            .frame(false),
                                    );
                                });
                            });
                    },
                );

                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(theme_rect)
                        .layout(egui::Layout::right_to_left(Align::Center)),
                    |ui| {
                        let light = self.settings.kind.is_light();
                        if super::icon_button(ui, Icon::Sun, 20.0, self.theme.text_secondary, false)
                            .a11y(if light {
                                crate::i18n::tr("Cambiar al tema oscuro")
                            } else {
                                crate::i18n::tr("Cambiar al tema claro")
                            })
                            .on_hover_text(if light { crate::i18n::tr("Tema oscuro") } else { crate::i18n::tr("Tema claro") })
                            .clicked()
                        {
                            actions.push(Action::ToggleTheme);
                        }
                        ui.add_space(6.0);
                        if super::icon_button(
                            ui,
                            Icon::Sliders,
                            20.0,
                            if self.appearance_window {
                                self.theme.accent
                            } else {
                                self.theme.text_secondary
                            },
                            self.appearance_window,
                        )
                        .a11y(crate::i18n::tr("Apariencia"))
                        .on_hover_text(crate::i18n::tr("Apariencia"))
                        .clicked()
                        {
                            self.appearance_window = !self.appearance_window;
                        }
                    },
                );
            });
    }

    // -- Panel lateral -------------------------------------------------------

    fn ui_sidebar(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let logo_id = self.logo.as_ref().map(|logo| logo.id());
        egui::SidePanel::left("apolo_sidebar")
            .resizable(false)
            .exact_width(224.0)
            .frame(
                egui::Frame::new()
                    .fill(self.theme.surface)
                    .inner_margin(egui::Margin::symmetric(12, 12)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // La marca ya está en la barra superior; aquí no se repite.
                        let _ = logo_id;

                        let views = [
                            (View::Home, Icon::Home, crate::i18n::tr("Inicio")),
                            (View::Library, Icon::Library, crate::i18n::tr("Biblioteca")),
                            (View::Favorites, Icon::MusicNote, crate::i18n::tr("Favoritos")),
                            (View::Albums, Icon::Disc, crate::i18n::tr("Álbumes")),
                            (View::Artists, Icon::Person, crate::i18n::tr("Artistas")),
                            (View::Queue, Icon::Queue, crate::i18n::tr("Cola de reproducción")),
                            (View::YouTube, Icon::YouTube, crate::i18n::tr("YouTube Music")),
                        ];
                        for (view, icon, label) in views {
                            // YouTube Music no existe en móvil: necesita yt-dlp.
                            if view == View::YouTube && !super::yt::AVAILABLE {
                                continue;
                            }
                            if nav_row(ui, icon, label, self.view == view, &self.theme).clicked() {
                                actions.push(Action::SetView(view));
                            }
                        }

                        ui.add_space(16.0);
                        ui.label(
                            RichText::new("PLAYLISTS")
                                .size(9.0)
                                .color(self.theme.text_secondary),
                        );
                        ui.add_space(4.0);

                        let playlists: Vec<(usize, String, usize)> = self
                            .playlists
                            .iter()
                            .enumerate()
                            .map(|(i, p)| (i, p.name.clone(), p.paths.len()))
                            .collect();

                        if playlists.is_empty() {
                            ui.label(
                                RichText::new(crate::i18n::tr("Aún no hay playlists."))
                                    .size(10.5)
                                    .color(self.theme.text_secondary),
                            );
                        }

                        for (index, name, count) in playlists {
                            let active = self.view == View::Playlist(index);
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 28.0),
                                Sense::click(),
                            );
                            let response = response.a11y_selected(
                                crate::i18n::trf("Playlist {name}", &[crate::i18n::Arg::Named("name", &(name))]),
                                active,
                            );
                            focus_ring(ui, rect, &response, self.theme.accent, 9.0);
                            let hover = ui.ctx().animate_bool_with_time(
                                response.id,
                                response.hovered(),
                                motion(ui, 0.12),
                            );
                            if ui.is_rect_visible(rect) {
                                let painter = ui.painter();
                                if active || hover > 0.01 {
                                    painter.rect_filled(
                                        rect,
                                        9.0,
                                        if active {
                                            self.theme.accent.gamma_multiply(0.18)
                                        } else {
                                            self.theme.card_background.gamma_multiply(hover)
                                        },
                                    );
                                }
                                let color = if active {
                                    self.theme.accent
                                } else {
                                    self.theme.text
                                };
                                paint_icon(
                                    painter,
                                    Rect::from_center_size(
                                        egui::pos2(rect.left() + 12.0, rect.center().y),
                                        Vec2::splat(11.0),
                                    ),
                                    Icon::MusicNote,
                                    color,
                                );
                                let text_rect = Rect::from_min_max(
                                    egui::pos2(rect.left() + 26.0, rect.top()),
                                    egui::pos2(rect.right() - 24.0, rect.bottom()),
                                );
                                painter.with_clip_rect(text_rect).text(
                                    egui::pos2(rect.left() + 26.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &name,
                                    FontId::proportional(12.0),
                                    color,
                                );
                                painter.text(
                                    egui::pos2(rect.right() - 6.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    format!("{count}"),
                                    FontId::proportional(9.5),
                                    self.theme.text_secondary,
                                );
                            }

                            let trash_rect = Rect::from_center_size(
                                egui::pos2(rect.right() - 12.0, rect.center().y),
                                Vec2::splat(16.0),
                            );
                            if hover > 0.2 {
                                paint_icon(
                                    ui.painter(),
                                    trash_rect.shrink(3.0),
                                    Icon::Trash,
                                    self.theme.text_secondary,
                                );
                            }
                            let trash = ui
                                .interact(
                                    trash_rect,
                                    response.id.with("borrar"),
                                    Sense::click(),
                                )
                                .a11y(crate::i18n::trf("Eliminar la playlist {name}", &[crate::i18n::Arg::Named("name", &(name))]));

                            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                            if trash.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.confirm = Some(Confirm {
                                    title: String::from(crate::i18n::tr("Eliminar playlist")),
                                    body: crate::i18n::trf("Se eliminará la playlist «{name}». Las canciones siguen en tu biblioteca y en el disco.", &[crate::i18n::Arg::Named("name", &(name))]),
                                    action: Action::DeletePlaylist(index),
                                });
                            } else if response.clicked() {
                                actions.push(Action::OpenPlaylist(index));
                            }
                        }

                        ui.add_space(6.0);
                        // Sugerencias de nombre.
                        ui.horizontal_wrapped(|ui| {
                            for suggestion in [
                                crate::i18n::tr("Para animar el día"),
                                crate::i18n::tr("Concentración"),
                                crate::i18n::tr("Noche tranquila"),
                                crate::i18n::tr("Entrenamiento"),
                                crate::i18n::tr("Lluvia"),
                            ] {
                                if appearance_chip(
                                    ui,
                                    suggestion,
                                    self.new_playlist_name == suggestion,
                                    self.theme.accent,
                                    &self.theme,
                                )
                                .clicked()
                                {
                                    self.new_playlist_name = suggestion.to_string();
                                }
                            }
                        });
                        ui.add_space(4.0);
                        egui::Frame::new()
                            .fill(self.theme.card_background)
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                self.theme.text.gamma_multiply(0.20),
                            ))
                            .corner_radius(egui::CornerRadius::same(9))
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let width = (ui.available_width() - 26.0).max(60.0);
                                    let response = ui.add(
                                        egui::TextEdit::singleline(&mut self.new_playlist_name)
                                            .hint_text(crate::i18n::tr("Nueva playlist…"))
                                            .desired_width(width)
                                            .frame(false),
                                    );
                                    let enter = response.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if super::icon_button(
                                        ui,
                                        Icon::Plus,
                                        16.0,
                                        self.theme.text_secondary,
                                        false,
                                    )
                                    .a11y(crate::i18n::tr("Crear playlist"))
                                    .clicked()
                                        || enter
                                    {
                                        actions.push(Action::CreatePlaylist);
                                    }
                                });
                            });

                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                rect,
                                Icon::Folder,
                                self.theme.text_secondary,
                            );
                            ui.label(
                                RichText::new(crate::i18n::tr("AÑADIR MÚSICA"))
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                        });
                        ui.add_space(4.0);
                        if appearance_chip(
                            ui,
                            crate::i18n::tr("Escanear carpetas"),
                            false,
                            self.theme.accent,
                            &self.theme,
                        )
                        .clicked()
                        {
                            actions.push(Action::ScanDefault);
                        }
                        ui.add_space(4.0);
                        // Las funciones de mantenimiento (ruta manual y reparación
                        // de títulos de YouTube) se ocultan tras «Más» para no
                        // ensuciar la sidebar.
                        ui.collapsing(crate::i18n::tr("Más"), |ui| {
                            let response = egui::Frame::new()
                                .fill(self.theme.card_background)
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    self.theme.text.gamma_multiply(0.20),
                                ))
                                .corner_radius(egui::CornerRadius::same(9))
                                .inner_margin(egui::Margin::symmetric(9, 5))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.path_input)
                                            .hint_text(crate::i18n::tr("Ruta de una carpeta…"))
                                            .desired_width(f32::INFINITY)
                                            .frame(false),
                                    )
                                })
                                .inner;
                            let enter = response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if enter && !self.path_input.trim().is_empty() {
                                actions.push(Action::AddFolder(self.path_input.clone()));
                                self.path_input.clear();
                            }

                            // Carpetas vigiladas: se escanean solas al abrir
                            // APOLO y cada 30 s, sin pulsar nada.
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(crate::i18n::tr("CARPETAS VIGILADAS"))
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                            let mut subfolders = self.settings.watch_subfolders;
                            if ui
                                .checkbox(
                                    &mut subfolders,
                                    RichText::new(crate::i18n::tr("Incluir subcarpetas")).size(10.0),
                                )
                                .on_hover_text(
                                    crate::i18n::tr("Al vigilar una carpeta, escanear también sus subcarpetas"),
                                )
                                .changed()
                            {
                                actions.push(Action::SetWatchSubfolders(subfolders));
                            }
                            let watch_response = egui::Frame::new()
                                .fill(self.theme.card_background)
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    self.theme.text.gamma_multiply(0.20),
                                ))
                                .corner_radius(egui::CornerRadius::same(9))
                                .inner_margin(egui::Margin::symmetric(9, 5))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.watch_input)
                                            .hint_text(crate::i18n::tr("Carpeta que se escanea sola…"))
                                            .desired_width(f32::INFINITY)
                                            .frame(false),
                                    )
                                })
                                .inner;
                            let watch_enter = watch_response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if watch_enter && !self.watch_input.trim().is_empty() {
                                actions.push(Action::WatchFolder(self.watch_input.clone()));
                                self.watch_input.clear();
                            }
                            ui.add_space(3.0);
                            if appearance_chip(
                                ui,
                                crate::i18n::tr("Vigilar"),
                                false,
                                self.theme.accent,
                                &self.theme,
                            )
                            .clicked()
                                && !self.watch_input.trim().is_empty()
                            {
                                actions.push(Action::WatchFolder(self.watch_input.clone()));
                                self.watch_input.clear();
                            }
                            for (index, folder) in
                                self.settings.watched_folders.clone().iter().enumerate()
                            {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(folder)
                                                .size(9.5)
                                                .color(self.theme.text_secondary),
                                        )
                                        .truncate(),
                                    );
                                    if appearance_chip(
                                        ui,
                                        crate::i18n::tr("Quitar"),
                                        false,
                                        self.theme.accent,
                                        &self.theme,
                                    )
                                    .clicked()
                                    {
                                        actions.push(Action::UnwatchFolder(index));
                                    }
                                });
                            }

                            ui.add_space(4.0);
                            if self.repair_rx.is_some() {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new(crate::i18n::trf("Reparando {}/{}", &[crate::i18n::Arg::Pos(&(self.repair_done)), crate::i18n::Arg::Pos(&(self.repair_total))]))
                                        .size(10.0)
                                        .color(self.theme.text_secondary),
                                    );
                                });
                            } else if super::yt::AVAILABLE
                                && self.yt_ok
                                && appearance_chip(
                                    ui,
                                    crate::i18n::tr("Reparar títulos de YouTube"),
                                    false,
                                    self.theme.text,
                                    &self.theme,
                                )
                                .clicked()
                            {
                                actions.push(Action::RepairYtTitles);
                            }

                            // Carátulas que faltan y copia de seguridad: también
                            // bajo «Más» para dejar la barra lateral limpia.
                            ui.add_space(4.0);
                            if let Some((done, total)) = self.cover_progress {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new(crate::i18n::trf("Buscando carátulas {done}/{total}…", &[crate::i18n::Arg::Named("done", &(done)), crate::i18n::Arg::Named("total", &(total))]))
                                            .size(10.0)
                                            .color(self.theme.text_secondary),
                                    );
                                });
                            } else if self.cover_rx.is_none()
                                && appearance_chip(
                                    ui,
                                    crate::i18n::tr("Buscar carátulas que faltan"),
                                    false,
                                    self.theme.text,
                                    &self.theme,
                                )
                                .on_hover_text(
                                    crate::i18n::tr("Busca en iTunes las carátulas que faltan y las guarda junto a cada pista"),
                                )
                                .clicked()
                            {
                                actions.push(Action::FetchMissingCovers);
                            }

                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(crate::i18n::tr("COPIA DE SEGURIDAD"))
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                            egui::Frame::new()
                                .fill(self.theme.card_background)
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    self.theme.text.gamma_multiply(0.20),
                                ))
                                .corner_radius(egui::CornerRadius::same(9))
                                .inner_margin(egui::Margin::symmetric(9, 5))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.backup_input)
                                            .hint_text(
                                                crate::i18n::tr("Ruta del .zip (vacío = apolo-copia.zip en datos)…"),
                                            )
                                            .desired_width(f32::INFINITY)
                                            .frame(false),
                                    );
                                });
                            ui.horizontal_wrapped(|ui| {
                                if appearance_chip(
                                    ui,
                                    crate::i18n::tr("Exportar copia"),
                                    false,
                                    self.theme.accent,
                                    &self.theme,
                                )
                                .on_hover_text(
                                    crate::i18n::tr("Crea un zip con biblioteca, playlists, cola, ajustes, audio, favoritos, estadísticas, historial y letras"),
                                )
                                .clicked()
                                {
                                    actions.push(Action::ExportBackup(self.backup_input.clone()));
                                }
                                if appearance_chip(
                                    ui,
                                    crate::i18n::tr("Importar copia"),
                                    false,
                                    self.theme.accent,
                                    &self.theme,
                                )
                                .on_hover_text(
                                    crate::i18n::tr("Sustituye los datos actuales por los de un zip de copia; pide confirmación"),
                                )
                                .clicked()
                                {
                                    actions.push(Action::ImportBackup(self.backup_input.clone()));
                                }
                            });
                        });

                        if !self.audio_ok {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(crate::i18n::tr("Sin dispositivo de audio."))
                                    .size(10.0)
                                    .color(Color32::from_rgb(235, 130, 120)),
                            );
                        }
                        if let Some(status) = &self.status {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(status)
                                    .size(10.0)
                                    .color(self.theme.text_secondary),
                            )
                            .on_hover_text(crate::i18n::trf("Los avisos también se guardan en {}", &[crate::i18n::Arg::Pos(&(super::logfile::path().display()))]));
                        }
                    });
            });
    }

    // -- Barra de reproducción ----------------------------------------------

    fn ui_player_bar(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let playing = self.st.playing;
        let elapsed = self.st.elapsed();
        let duration = self.st.duration();
        let cover = self.st.cover.as_ref().map(|texture| texture.id());
        let seed = self
            .st
            .current()
            .map(|entry| path_seed(&entry.path))
            .unwrap_or(3);
        let title = self
            .st
            .current()
            .map(|entry| entry.title.clone())
            .unwrap_or_else(|| String::from(crate::i18n::tr("Sin reproducción")));
        let artist = self
            .st
            .current()
            .map(|entry| entry.artist.clone())
            .unwrap_or_default();
        let loop_mode = self.loop_mode;
        let shuffle = self.shuffle;
        let volume = self.st.volume;

        egui::TopBottomPanel::bottom("apolo_player")
            .exact_height(94.0)
            .frame(
                egui::Frame::new()
                    .fill(self.theme.surface)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                let width = ui.available_width();
                let (row, _) = ui.allocate_exact_size(Vec2::new(width, 66.0), Sense::hover());

                let side_width = 234.0_f32.min(width * 0.32);
                let right_width = 238.0_f32.min(width * 0.26);
                let left_rect = Rect::from_min_size(row.min, Vec2::new(side_width, row.height()));
                let right_rect = Rect::from_min_size(
                    egui::pos2(row.right() - right_width, row.top()),
                    Vec2::new(right_width, row.height()),
                );
                let center_rect = Rect::from_min_max(
                    egui::pos2(left_rect.right() + 14.0, row.top()),
                    egui::pos2(right_rect.left() - 14.0, row.bottom()),
                );

                // Portada y datos de la pista.
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(left_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |ui| {
                        let (cover_rect, cover_resp) =
                            ui.allocate_exact_size(Vec2::splat(54.0), Sense::click());
                        draw_cover(ui.painter(), cover_rect, cover, seed, 11.0, &self.theme);
                        if cover_resp
                            .a11y(crate::i18n::tr("Abrir la vista Ahora suena"))
                            .on_hover_text(crate::i18n::tr("Ahora suena"))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            actions.push(Action::ToggleNowPlaying);
                        }
                        ui.add_space(11.0);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(title.clone()).size(12.5).strong(),
                                    )
                                    .truncate(),
                                );
                                if playing {
                                    super::equalizer(ui, true, self.theme.accent);
                                }
                            });
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&artist)
                                        .size(10.0)
                                        .color(self.theme.text_secondary),
                                )
                                .truncate(),
                            );
                        });
                    },
                );

                // Controles y progreso.
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(center_rect)
                        .layout(egui::Layout::top_down(Align::Center)),
                    |ui| {
                        // Centrar el bloque de controles en su columna.
                        const PREV: f32 = 30.0;
                        const PLAY: f32 = 38.0;
                        const NEXT: f32 = 30.0;
                        const STOP: f32 = 26.0;
                        const GAP: f32 = 10.0;
                        // Los botones se colocan a mano sobre una misma línea: con
                        // `ui.horizontal` y alturas distintas, «Anterior» quedaba
                        // unos píxeles más alto que el resto.
                        let (row_rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), PLAY),
                            egui::Sense::hover(),
                        );
                        let main_width = PREV + PLAY + NEXT + 2.0 * GAP;
                        let mut x = row_rect.center().x - main_width * 0.5;
                        let mut button_rect = |width: f32| {
                            let rect = Rect::from_center_size(
                                egui::pos2(x + width * 0.5, row_rect.center().y),
                                Vec2::splat(width),
                            );
                            x += width + GAP;
                            rect
                        };
                        let prev_rect = button_rect(PREV);
                        let play_rect = button_rect(PLAY);
                        let next_rect = button_rect(NEXT);
                        let stop_rect = button_rect(STOP);
                        drop(button_rect);

                        if super::icon_button_at(
                            ui,
                            prev_rect,
                            ui.id().with("transport-prev"),
                            Icon::Prev,
                            self.theme.text,
                            false,
                        )
                        .a11y(crate::i18n::tr("Anterior"))
                        .on_hover_text(crate::i18n::tr("Anterior"))
                        .clicked()
                        {
                            actions.push(Action::Prev);
                        }
                        if super::play_button_at(
                            ui,
                            play_rect,
                            ui.id().with("transport-play"),
                            playing,
                            self.theme.accent,
                            self.theme.background,
                        )
                        .a11y(if playing { crate::i18n::tr("Pausa") } else { crate::i18n::tr("Reproducir") })
                        .clicked()
                        {
                            actions.push(Action::PlayPause);
                        }
                        if super::icon_button_at(
                            ui,
                            next_rect,
                            ui.id().with("transport-next"),
                            Icon::Next,
                            self.theme.text,
                            false,
                        )
                        .a11y(crate::i18n::tr("Siguiente"))
                        .on_hover_text(crate::i18n::tr("Siguiente"))
                        .clicked()
                        {
                            actions.push(Action::Next);
                        }
                        if super::icon_button_at(
                            ui,
                            stop_rect,
                            ui.id().with("transport-stop"),
                            Icon::Stop,
                            self.theme.text,
                            false,
                        )
                        .a11y(crate::i18n::tr("Detener"))
                        .on_hover_text(crate::i18n::tr("Detener"))
                        .clicked()
                        {
                            actions.push(Action::Stop);
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(fmt_time(elapsed))
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                            let bar_width = (ui.available_width() - 62.0).max(60.0);
                            let fraction = if duration > 0.0 {
                                (elapsed / duration) as f32
                            } else {
                                0.0
                            };
                            if let Some(value) =
                                seek_bar(ui, fraction, bar_width, &self.theme, false, crate::i18n::tr("Progreso de la pista"))
                            {
                                actions.push(Action::Seek(value as f64 * duration));
                            }
                            ui.label(
                                RichText::new(fmt_time(duration))
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                        });
                    },
                );

                // Volumen, repetir y aleatorio.
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(right_rect)
                        .layout(egui::Layout::right_to_left(Align::Center)),
                    |ui| {
                        let (vol_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        paint_icon(
                            ui.painter(),
                            vol_rect.shrink(1.0),
                            Icon::Volume,
                            self.theme.text_secondary,
                        );
                        ui.add_space(4.0);
                        let slider_width = (right_width - 156.0).max(46.0);
                        if let Some(value) =
                            seek_bar(ui, volume, slider_width, &self.theme, true, crate::i18n::tr("Volumen"))
                        {
                            actions.push(Action::SetVolume(value));
                        }

                        let loop_active = loop_mode != super::LoopMode::Off;
                        if super::icon_button(
                            ui,
                            Icon::from_loop(loop_mode),
                            20.0,
                            if loop_active {
                                self.theme.accent
                            } else {
                                self.theme.text_secondary
                            },
                            loop_active,
                        )
                        .a11y(crate::i18n::trf("Repetir: {}", &[crate::i18n::Arg::Pos(&(loop_mode.label()))]))
                        .on_hover_text(crate::i18n::trf("Repetir: {} · clic para cambiar", &[crate::i18n::Arg::Pos(&(loop_mode.label()))]))
                        .clicked()
                        {
                            actions.push(Action::CycleLoop);
                        }

                        if super::icon_button(
                            ui,
                            Icon::Shuffle,
                            20.0,
                            if shuffle {
                                self.theme.accent
                            } else {
                                self.theme.text_secondary
                            },
                            shuffle,
                        )
                        .a11y(if shuffle {
                            crate::i18n::tr("Desactivar el aleatorio")
                        } else {
                            crate::i18n::tr("Activar el aleatorio")
                        })
                        .on_hover_text(crate::i18n::tr("Aleatorio"))
                        .clicked()
                        {
                            actions.push(Action::ToggleShuffle);
                        }

                        // Menú ⋯: temporizador y ecualizador (los menos usados)
                        // se agrupan para no saturar la barra inferior.
                        let sleep_left = self
                            .sleep_at
                            .map(|at| at.saturating_duration_since(Instant::now()));
                        let eq_on = self.eq.lock().unwrap_or_else(|e| e.into_inner()).enabled;
                        let menu_color = if sleep_left.is_some() || eq_on {
                            self.theme.accent
                        } else {
                            self.theme.text_secondary
                        };
                        ui.menu_button(egui::RichText::new("⋯").color(menu_color), |ui| {
                            let timer_label = match sleep_left {
                                Some(left) => crate::i18n::trf("Temporizador: quedan {} · clic para cambiar", &[crate::i18n::Arg::Pos(&(fmt_time(left.as_secs_f64())))]),
                                None => String::from(crate::i18n::tr("Temporizador de apagado")),
                            };
                            if appearance_chip(ui, &timer_label, false, self.theme.accent, &self.theme)
                                .clicked()
                            {
                                self.sleep_window = !self.sleep_window;
                                ui.close();
                            }
                            if appearance_chip(
                                ui,
                                crate::i18n::tr("Ecualizador y fundido cruzado"),
                                false,
                                self.theme.accent,
                                &self.theme,
                            )
                            .clicked()
                            {
                                self.eq_window = !self.eq_window;
                                ui.close();
                            }
                        });
                    },
                );
            });
    }

    // -- Contenido -----------------------------------------------------------

    /// Colores del fondo de «Ahora suena»: los de la portada actual o, si no
    /// hay, los del tema.
    fn np_colors(&self) -> (Color32, Color32, Color32) {
        if let (Some(entry), Some((path, top, bottom, accent))) =
            (self.st.current(), self.np_cover.as_ref())
        {
            if &entry.path == path {
                return (*top, *bottom, *accent);
            }
        }
        (
            lerp_color(self.theme.cover_fallback, self.theme.accent, 0.35),
            Color32::from_rgb(10, 11, 16),
            self.theme.accent,
        )
    }

    /// Vista «Ahora suena»: portada grande centrada sobre un degradado del
    /// color de la portada, con título, artista, álbum y letra. La barra de
    /// abajo mantiene controles, progreso y volumen.
    fn ui_now_playing(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let (top, bottom, accent) = self.np_colors();
        let text = Color32::from_rgb(246, 247, 252);
        let dim = Color32::from_rgba_unmultiplied(255, 255, 255, 176);
        let faint = Color32::from_rgba_unmultiplied(255, 255, 255, 112);
        let np_theme = CustomTheme {
            background: bottom,
            surface: bottom,
            card_background: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
            text,
            text_secondary: dim,
            accent,
            accent_secondary: top,
            cover_fallback: top,
            cover_size: self.theme.cover_size,
            row_height: self.theme.row_height,
            spacing: self.theme.spacing,
        };

        let entry = self.st.current().cloned();
        let title = entry
            .as_ref()
            .map(|e| e.title.clone())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| String::from(crate::i18n::tr("Sin reproducción")));
        let artist = entry
            .as_ref()
            .map(|e| e.artist.trim().to_string())
            .unwrap_or_default();
        let album = entry
            .as_ref()
            .map(|e| e.album.trim().to_string())
            .unwrap_or_default();
        let cover = self.st.cover.as_ref().map(|texture| texture.id());
        let seed = entry.as_ref().map(|e| path_seed(&e.path)).unwrap_or(3);
        let has_lyrics = self.lyrics.has_text();
        let active = if self.lyrics.is_synced() {
            self.lyrics.index_at(self.st.elapsed())
        } else {
            None
        };
        let lines = self.lyrics.lines.clone();
        let plain = self.lyrics.plain.clone();
        let mut scrolled = self.lyrics_scrolled;

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bottom).inner_margin(egui::Margin::same(22)))
            .show(ctx, |ui| {
                // Fondo: degradado vertical del color de la portada al oscuro,
                // con un halo suave del acento detrás de la carátula.
                let full = ui.max_rect().expand2(Vec2::new(22.0, 22.0));
                paint_gradient(ui.painter(), full, top, bottom);
                let glow = full.center() + Vec2::new(0.0, -full.height() * 0.05);
                for step in 0..4 {
                    let radius = full.width().min(full.height()) * (0.26 + step as f32 * 0.07);
                    ui.painter()
                        .circle_filled(glow, radius, accent.gamma_multiply(0.045));
                }

                // Arriba: volver, rótulo y, a la derecha, favorito y cola.
                ui.horizontal(|ui| {
                    if appearance_chip(ui, crate::i18n::tr("← Volver"), false, accent, &np_theme)
                        .on_hover_text(crate::i18n::tr("Cerrar la vista (Esc)"))
                        .clicked()
                    {
                        actions.push(Action::ToggleNowPlaying);
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new(crate::i18n::tr("AHORA SUENA")).size(9.5).color(faint));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if let Some(index) = self.current_library_index() {
                            let is_fav = self.favorites.contains(&self.st.library[index].path);
                            let label = if is_fav {
                                crate::i18n::tr("♥ Favorito")
                            } else {
                                crate::i18n::tr("♡ Favorito")
                            };
                            if appearance_chip(ui, label, is_fav, accent, &np_theme)
                                .on_hover_text(crate::i18n::tr("Marcar o quitar de favoritos"))
                                .clicked()
                            {
                                actions.push(Action::ToggleFavorite(index));
                            }
                            ui.add_space(4.0);
                        }
                        let queue_label = if self.settings.now_queue {
                            crate::i18n::tr("Ocultar cola")
                        } else {
                            crate::i18n::tr("Cola")
                        };
                        if appearance_chip(
                            ui,
                            queue_label,
                            self.settings.now_queue,
                            accent,
                            &np_theme,
                        )
                        .on_hover_text(crate::i18n::tr("Mostrar u ocultar la cola (se guarda en los ajustes)"))
                        .clicked()
                        {
                            actions.push(Action::ToggleNowQueue);
                        }
                    });
                });

                let body = ui.available_rect_before_wrap();
                let queue_w = if self.settings.now_queue && body.width() >= 720.0 {
                    (body.width() * 0.26).clamp(230.0, 330.0)
                } else {
                    0.0
                };
                let main_w =
                    (body.width() - if queue_w > 0.0 { queue_w + 16.0 } else { 0.0 }).max(0.0);
                let main_rect = Rect::from_min_size(body.min, Vec2::new(main_w, body.height()));

                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(main_rect),
                    |ui| {
                let avail = ui.available_size();
                let cover_side = (avail.x * 0.50).min(avail.y * 0.50).clamp(132.0, 440.0);
                let lyrics_h = if has_lyrics {
                    (avail.y * 0.16).clamp(56.0, 110.0)
                } else {
                    0.0
                };
                let text_h = 96.0;
                let total = cover_side + text_h + lyrics_h + if has_lyrics { 8.0 } else { 0.0 };
                ui.add_space(((avail.y - total) * 0.5).max(6.0));

                // Carátula grande centrada, con sombra.
                let (row_rect, _) =
                    ui.allocate_exact_size(Vec2::new(avail.x, cover_side), Sense::hover());
                let dest = Rect::from_center_size(row_rect.center(), Vec2::splat(cover_side));
                ui.painter().rect_filled(
                    dest.translate(Vec2::new(0.0, 10.0)).expand(6.0),
                    18.0,
                    Color32::from_black_alpha(80),
                );
                match cover {
                    Some(id) => {
                        ui.painter().image(
                            id,
                            dest,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    None => draw_cover(ui.painter(), dest, None, seed, 14.0, &np_theme),
                }

                // Título, artista y álbum.
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.add(
                        egui::Label::new(RichText::new(&title).size(23.0).strong().color(text))
                            .truncate(),
                    );
                    if !artist.is_empty() {
                        ui.add(
                            egui::Label::new(RichText::new(&artist).size(14.0).color(dim))
                                .truncate(),
                        );
                    }
                    if !album.is_empty() && album != artist {
                        ui.add_space(2.0);
                        ui.label(RichText::new(&album).size(10.5).color(faint));
                    }
                });

                // Letra: la línea que suena queda resaltada y centrada.
                if has_lyrics {
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height(lyrics_h)
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                if !lines.is_empty() {
                                    for (index, line) in lines.iter().enumerate() {
                                        let is_active = Some(index) == active;
                                        let line_text = if line.text.trim().is_empty() {
                                            "♪"
                                        } else {
                                            line.text.as_str()
                                        };
                                        let rich = if is_active {
                                            RichText::new(line_text)
                                                .size(15.0)
                                                .strong()
                                                .color(text)
                                        } else {
                                            RichText::new(line_text)
                                                .size(12.5)
                                                .color(faint)
                                        };
                                        let response = ui.label(rich);
                                        if is_active && scrolled != Some(index) {
                                            response.scroll_to_me(Some(egui::Align::Center));
                                            scrolled = Some(index);
                                        }
                                    }
                                } else {
                                    ui.label(RichText::new(&plain).size(12.5).color(faint));
                                }
                            });
                        });
                }
                    },
                );

                if queue_w > 0.0 {
                    let queue_rect = Rect::from_min_max(
                        egui::pos2(body.right() - queue_w, body.top()),
                        body.max,
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(queue_rect), |ui| {
                        self.ui_now_queue(ui, actions, &np_theme);
                    });
                }
            });
        self.lyrics_scrolled = scrolled;
    }

    /// Cola lateral de «Ahora suena»: las pistas que vienen después de la
    /// actual. Un clic salta a esa pista.
    fn ui_now_queue(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>, np_theme: &CustomTheme) {
        let text = Color32::from_rgb(246, 247, 252);
        let dim = Color32::from_rgba_unmultiplied(255, 255, 255, 176);
        let faint = Color32::from_rgba_unmultiplied(255, 255, 255, 112);
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 70))
            .stroke(egui::Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, 28),
            ))
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.label(RichText::new(crate::i18n::tr("A CONTINUACIÓN")).size(9.5).color(faint));
                let start = self.st.queue_position + 1;
                let upcoming: Vec<usize> = (start..self.st.queue.len()).collect();
                if upcoming.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(crate::i18n::tr("No hay más pistas en la cola."))
                            .size(11.0)
                            .color(faint),
                    );
                    return;
                }
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for position in upcoming {
                            let Some(&lib_idx) = self.st.queue.get(position) else {
                                continue;
                            };
                            let Some(entry) = self.st.library.get(lib_idx) else {
                                continue;
                            };
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 44.0),
                                Sense::click(),
                            );
                            let response = response
                                .on_hover_text(format!("{} — {}", entry.title, entry.artist));
                            if response.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    9.0,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                                );
                            }
                            focus_ring(ui, rect, &response, np_theme.accent, 9.0);
                            let thumb = self
                                .thumbs
                                .get(&entry.path)
                                .and_then(|t| t.as_ref())
                                .map(|t| t.id());
                            let cover_rect = Rect::from_center_size(
                                egui::pos2(rect.left() + 20.0, rect.center().y),
                                Vec2::splat(30.0),
                            );
                            draw_cover(
                                ui.painter(),
                                cover_rect,
                                thumb,
                                path_seed(&entry.path),
                                8.0,
                                np_theme,
                            );
                            let clip = Rect::from_min_max(
                                egui::pos2(rect.left() + 42.0, rect.top()),
                                egui::pos2(rect.right() - 4.0, rect.bottom()),
                            );
                            let painter = ui.painter().with_clip_rect(clip);
                            painter.text(
                                egui::pos2(rect.left() + 42.0, rect.center().y - 7.0),
                                Align2::LEFT_CENTER,
                                &entry.title,
                                FontId::proportional(12.0),
                                text,
                            );
                            let artist = if entry.artist.trim().is_empty() {
                                crate::i18n::tr("Desconocido")
                            } else {
                                entry.artist.trim()
                            };
                            painter.text(
                                egui::pos2(rect.left() + 42.0, rect.center().y + 8.0),
                                Align2::LEFT_CENTER,
                                artist,
                                FontId::proportional(9.5),
                                dim,
                            );
                            if response.clicked() {
                                actions.push(Action::Select(position));
                            }
                        }
                    });
            });
    }

    /// Tema, acento y densidad. Lo comparten la ventana de apariencia del
    /// escritorio y la pantalla de ajustes del móvil.
    fn ui_appearance_controls(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        appearance_label(ui, crate::i18n::tr("TEMA"), &self.theme);
        theme_chips(ui, &self.theme, self.settings.kind, actions);

        ui.add_space(10.0);
        appearance_label(ui, crate::i18n::tr("COLOR DE ACENTO"), &self.theme);
        accent_swatches(ui, &self.theme, self.settings.accent, actions);

        ui.add_space(10.0);
        appearance_label(ui, crate::i18n::tr("DENSIDAD"), &self.theme);
        density_chips(ui, &self.theme, self.settings.density, actions);

        ui.add_space(10.0);
        appearance_label(ui, crate::i18n::tr("ESCALA DE INTERFAZ"), &self.theme);
        let mut scale = (self.settings.scale * 100.0).round() as i32;
        if ui
            .add(
                egui::Slider::new(&mut scale, 90..=150)
                    .step_by(5.0)
                    .suffix(" %")
                    .text(crate::i18n::tr("Texto y controles")),
            )
            .changed()
        {
            actions.push(Action::SetScale(scale as f32 / 100.0));
        }

        ui.add_space(10.0);
        appearance_label(ui, "IDIOMA / LANGUAGE", &self.theme);
        let current_lang = if crate::i18n::english() { crate::Lang::En } else { crate::Lang::Es };
        ui.horizontal(|ui| {
            for lang in [crate::Lang::Es, crate::Lang::En] {
                if appearance_chip(ui, lang.label(), current_lang == lang, self.theme.accent, &self.theme)
                    .clicked()
                    && current_lang != lang
                {
                    actions.push(Action::SetLang(lang));
                }
            }
        });

        ui.add_space(10.0);
        appearance_label(ui, crate::i18n::tr("MOVIMIENTO"), &self.theme);
        let mut reduce = self.settings.reduce_motion;
        if ui
            .checkbox(&mut reduce, crate::i18n::tr("Reducir las animaciones"))
            .changed()
        {
            actions.push(Action::SetReduceMotion(reduce));
        }

        ui.add_space(10.0);
        if appearance_chip(ui, crate::i18n::tr("Atajos de teclado (F1)"), false, self.theme.accent, &self.theme)
            .clicked()
        {
            self.shortcuts_window = true;
        }
    }

    fn ui_content(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.theme.background)
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                // La foto elegida va detrás de todo el contenido del panel.
                self.paint_background(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| self.ui_view(ui, actions));
            });
    }

    /// Vista del panel central: todo lo que no es la estructura de la ventana
    /// (barra superior, lateral, reproductor y barra inferior del móvil).
    fn ui_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let view = self.view.clone();
        match &view {
            View::Home => self.ui_home(ui, actions),
            View::Library => self.ui_library(ui, actions),
            View::Favorites => self.ui_favorites(ui, actions),
            View::Albums => self.ui_albums(ui, actions),
            View::Artists => self.ui_artists(ui, actions),
            View::Album(album) => self.ui_album_detail(ui, album, actions),
            View::Artist(artist) => self.ui_artist_detail(ui, artist, actions),
            View::Queue => self.ui_queue(ui, actions),
            View::YouTube => self.ui_youtube(ui, actions),
            View::Playlist(index) => self.ui_playlist(ui, *index, actions),
            View::History => self.ui_history(ui, actions),
        }
    }

    /// Cabecera con portada grande, título y acciones.
    fn hero_inner<F>(
        &self,
        ui: &mut egui::Ui,
        kicker: &str,
        title: &str,
        subtitle: &str,
        cover: Option<egui::TextureId>,
        seed: u64,
        primary: F,
        enabled: bool,
        compact: bool,
        actions: &mut Vec<Action>,
    ) where
        F: Fn() -> Action,
    {
        let width = ui.available_width();
        // En una columna estrecha la portada se encoge: el texto y los botones
        // necesitan el ancho que se lleva.
        let cover_size = if width < NARROW_MAX_WIDTH {
            (width * 0.34).clamp(84.0, 150.0)
        } else if compact {
            (self.theme.cover_size * 0.72).round().max(80.0)
        } else {
            self.theme.cover_size
        };
        let light = self.settings.kind.is_light();
        // En ventanas estrechas los botones se envuelven en dos filas: la tarjeta crece
        // para que no queden colgando fuera del borde. En la versión compacta
        // la columna de texto conserva rótulo, título, datos y acciones, así
        // que necesita casi el mismo hueco vertical que la tarjeta normal
        // (con 44 las píldoras se salían por debajo del borde).
        // La cabecera compacta aprieta el ritmo vertical en lugar de recortar
        // contenido: así conserva rótulo, datos y acciones dentro del borde.
        let (gap_small, gap_large, pad_y) = if compact {
            (6.0, 10.0, 14.0)
        } else {
            (8.0, 12.0, 20.0)
        };
        // El alto sale del contenido medido (los datos y las acciones pueden
        // ocupar una o dos filas) más un margen, en vez de un hueco fijo: con
        // la densidad compacta la portada se encoge y las píldoras acababan
        // saliéndose por debajo del borde de la tarjeta.
        let column = (width - 44.0) - cover_size - (self.theme.spacing + 14.0);
        let content = hero_content_height(ui, subtitle, compact, column, gap_small, gap_large);
        let extra = if width < NARROW_MAX_WIDTH {
            (content + 2.0 * pad_y + 21.0 - cover_size).max(0.0)
        } else {
            // En escritorio se conserva el aire de siempre como mínimo.
            let base = if compact { 88.0 } else { 64.0 };
            (content + 2.0 * pad_y + 18.0 - cover_size).max(base)
        };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, cover_size + extra), Sense::hover());
        // En temas claros, el acento se aclara hacia blanco: oscurecerlo deja
        // un degradado grisáceo que rompe con el resto de la paleta.
        let glow = if light {
            // Antes: 0.78 hacia blanco dejaba el hero lavado y casi invisible.
            // 0.50 conserva el violeta/azul del acento sin perder la suavidad.
            super::tint(self.theme.accent, 0.50)
        } else {
            self.theme.accent.gamma_multiply(0.38)
        };
        gradient_block(ui.painter(), rect, self.theme.card_background, glow, 18.0);

        // Decoración: onda a la derecha y brillo superior, siempre dentro de la
        // tarjeta para no invadir el resto del panel.
        {
            let painter = ui.painter().with_clip_rect(rect.shrink(1.0));
            hero_wave(&painter, rect, seed, self.theme.accent, light);
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 20.0, rect.top() + 1.5),
                    egui::pos2(rect.right() - 20.0, rect.top() + 1.5),
                ],
                egui::Stroke::new(
                    1.0_f32,
                    if light {
                        Color32::WHITE.gamma_multiply(0.65)
                    } else {
                        Color32::WHITE.gamma_multiply(0.07)
                    },
                ),
            );
        }

        let inner = rect.shrink2(Vec2::new(22.0, pad_y));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                let size = Vec2::splat(cover_size);
                let (cover_rect, _) = ui.allocate_exact_size(size, Sense::hover());
                // Halo de color y sombra bajo la portada, antes de dibujarla.
                ui.painter().circle_filled(
                    cover_rect.center(),
                    cover_size * 0.66,
                    self.theme.accent.gamma_multiply(0.10),
                );
                // La sombra solo tiene sentido bajo una portada real: con el
                // respaldo plano se veía como un segundo cuadrado desplazado.
                if cover.is_some() {
                    ui.painter().rect_filled(
                        cover_rect.translate(Vec2::new(0.0, 6.0)),
                        16.0,
                        Color32::from_black_alpha(if light { 26 } else { 70 }),
                    );
                }
                match cover {
                    Some(id) => {
                        // Se coloca en el rectángulo ya reservado (con `ui.add`
                        // se abriría un hueco nuevo y la sombra quedaba suelta).
                        ui.put(
                            cover_rect,
                            egui::Image::from_texture(egui::load::SizedTexture::new(id, size))
                                .corner_radius(egui::CornerRadius::same(16))
                                .fit_to_exact_size(size),
                        );
                    }
                    None => draw_cover(ui.painter(), cover_rect, None, seed, 16.0, &self.theme),
                }
                ui.painter().rect_stroke(
                    cover_rect,
                    16.0,
                    egui::Stroke::new(1.0_f32, Color32::WHITE.gamma_multiply(0.14)),
                    egui::StrokeKind::Inside,
                );

                ui.add_space(self.theme.spacing + 14.0);
                ui.vertical(|ui| {
                    hero_kicker(ui, kicker, &self.theme);
                    ui.add_space(gap_small);
                    ui.label(RichText::new(title).size(if compact { 24.0 } else { 32.0 }).strong());
                    ui.add_space(gap_small);
                    // Los subtítulos con «·» son datos: cada uno en su cápsula.
                    let segments: Vec<&str> = subtitle
                        .split(" · ")
                        .map(str::trim)
                        .filter(|part| !part.is_empty())
                        .collect();
                    if segments.len() >= 2 {
                        hero_chips(ui, &segments, &self.theme);
                    } else {
                        ui.label(
                            RichText::new(subtitle)
                                .size(11.0)
                                .color(self.theme.text_secondary),
                        );
                    }
                    ui.add_space(gap_large);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_enabled_ui(enabled, |ui| {
                            // Sin nada que reproducir, los botones desactivados
                            // se veian como un borrón: mejor no dibujarlos y
                            // dejar el aviso de la lista vacía.
                            if !enabled {
                                return;
                            }
                            if hero_pill(
                                ui,
                                crate::i18n::tr("Reproducir"),
                                Icon::Play,
                                self.theme.accent,
                                self.theme.background,
                                true,
                                enabled,
                                PILL_ICON,
                            )
                            .on_hover_text(crate::i18n::tr("Reproducir"))
                            .clicked()
                            {
                                actions.push(primary());
                            }
                            // Secundaria neutra: el segundo color de la paleta
                            // (rosa junto a violeta) parecía otro producto.
                            if hero_pill(
                                ui,
                                crate::i18n::tr("Aleatorio"),
                                Icon::Shuffle,
                                self.theme.text,
                                self.theme.background,
                                false,
                                enabled,
                                PILL_ICON,
                            )
                            .on_hover_text(crate::i18n::tr("Reproducir en aleatorio"))
                            .clicked()
                            {
                                if !self.shuffle {
                                    actions.push(Action::ToggleShuffle);
                                }
                                actions.push(primary());
                            }
                        });
                    });
                });
            },
        );

        ui.add_space(self.theme.spacing + 4.0);
    }

    // Atajos para no tocar las firmas de las llamadas existentes (móvil incluido).
    fn hero<F>(
        &self,
        ui: &mut egui::Ui,
        kicker: &str,
        title: &str,
        subtitle: &str,
        cover: Option<egui::TextureId>,
        seed: u64,
        primary: F,
        enabled: bool,
        actions: &mut Vec<Action>,
    ) where
        F: Fn() -> Action,
    {
        self.hero_inner(
            ui, kicker, title, subtitle, cover, seed, primary, enabled, false, actions,
        )
    }

    fn hero_compact<F>(
        &self,
        ui: &mut egui::Ui,
        kicker: &str,
        title: &str,
        subtitle: &str,
        cover: Option<egui::TextureId>,
        seed: u64,
        primary: F,
        enabled: bool,
        actions: &mut Vec<Action>,
    ) where
        F: Fn() -> Action,
    {
        self.hero_inner(
            ui, kicker, title, subtitle, cover, seed, primary, enabled, true, actions,
        )
    }

    // -- Inicio --------------------------------------------------------------

    fn ui_home(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let total = self.st.library.len();
        let mut seen_artists: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        let mut artists: Vec<String> = Vec::new();
        for entry in &self.st.library {
            let artist = entry.artist.trim();
            if !artist.is_empty() && seen_artists.insert(artist.to_string()) {
                artists.push(artist.to_string());
            }
        }
        let plays_total: u64 = self.st.plays.values().copied().sum();
        let cover = self.st.library.iter().find_map(|entry| {
            self.thumbs
                .get(&entry.path)
                .and_then(|texture| texture.as_ref())
                .map(|texture| texture.id())
        });
        let seed = self
            .st
            .library
            .first()
            .map(|entry| path_seed(&entry.path))
            .unwrap_or(7);
        let subtitle = if total == 0 {
            String::from(crate::i18n::tr("Tu música recién agregada y lo que más suena"))
        } else {
            format!(
                "{} · {} · {}",
                plural(total, crate::i18n::tr("canción"), crate::i18n::tr("canciones")),
                plural(artists.len(), crate::i18n::tr("artista"), crate::i18n::tr("artistas")),
                plural(
                    plays_total as usize,
                    crate::i18n::tr("reproducción"),
                    crate::i18n::tr("reproducciones"),
                )
            )
        };
        self.hero(
            ui,
            crate::i18n::tr("INICIO"),
            crate::i18n::tr("Inicio"),
            &subtitle,
            cover,
            seed,
            || Action::PlayLibrary(0),
            total > 0,
            actions,
        );

        if total == 0 {
            ui.add_space(18.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(crate::i18n::tr("Todavía no hay canciones guardadas."))
                        .size(12.5)
                        .color(self.theme.text_secondary),
                );
                ui.add_space(10.0);
                if accent_button(ui, crate::i18n::tr("Escanear carpetas"), &self.theme).clicked() {
                    actions.push(Action::ScanDefault);
                }
            });
            return;
        }

        // Botón Sorpresa: redescubre una pista no escuchada.
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if accent_button(ui, crate::i18n::tr("🎲 Sorpresa"), &self.theme).clicked() && total > 0 {
                actions.push(Action::Surprise);
            }
            ui.add_space(6.0);
            if accent_button(ui, crate::i18n::tr("🌅 Mix del día"), &self.theme).clicked() && total > 0 {
                actions.push(Action::DailyMix);
            }
        });
        egui::Frame::new()
            .fill(self.theme.card_background)
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(crate::i18n::tr("Redescubre una canción que no has escuchado"))
                        .size(10.0)
                        .color(self.theme.text_secondary),
                );
            });
        ui.add_space(6.0);

        // Cabecera del tablero: rótulo y botón de personalización.
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(self.theme.card_background)
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(crate::i18n::tr("TU INICIO"))
                            .size(9.0)
                            .strong()
                            .color(self.theme.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let label = if self.home_customize { crate::i18n::tr("Cerrar") } else { crate::i18n::tr("Personalizar") };
                        if appearance_chip(
                            ui,
                            label,
                            self.home_customize,
                            self.theme.accent,
                            &self.theme,
                        )
                        .clicked()
                        {
                            self.home_customize = !self.home_customize;
                        }
                    });
                });
            });
        ui.add_space(10.0);

        if self.home_customize {
            self.home_customizer(ui);
            ui.add_space(10.0);
        }

        // Entrada escalonada: cada tarjeta aparece con un pequeño retardo.
        let elapsed = self
            .home_anim_at
            .map(|at| at.elapsed().as_secs_f32())
            .unwrap_or(1.0);
        if elapsed < 1.4 {
            ui.ctx().request_repaint();
        }

        let widgets = self.settings.home_widgets.clone();
        let width = ui.available_width();
        let two_cols = width >= 760.0;
        let gap = 12.0;
        let half = (width - gap) / 2.0;

        // Se agrupan en filas: dos tarjetas medianas, o una a lo ancho.
        let mut rows: Vec<Vec<(HomeWidget, f32, f32)>> = Vec::new();
        let mut row: Vec<(HomeWidget, f32, f32)> = Vec::new();
        let mut draw_index = 0usize;
        for (widget, visible, wide) in &widgets {
            if !visible {
                continue;
            }
            let alpha = ease_out((elapsed - draw_index as f32 * 0.045) / 0.30);
            draw_index += 1;
            if two_cols && !*wide {
                row.push((*widget, half, alpha));
                if row.len() == 2 {
                    rows.push(std::mem::take(&mut row));
                }
            } else {
                if !row.is_empty() {
                    rows.push(std::mem::take(&mut row));
                }
                rows.push(vec![(*widget, width, alpha)]);
            }
        }
        if !row.is_empty() {
            rows.push(row);
        }

        for cards in rows {
            ui.horizontal_top(|ui| {
                for (position, (widget, card_width, alpha)) in cards.iter().enumerate() {
                    if position > 0 {
                        ui.add_space(gap);
                    }
                    self.home_card(ui, *widget, *card_width, *alpha, actions);
                }
            });
            ui.add_space(gap);
        }
    }

    /// Panel para mostrar, ocultar, reordenar y ensanchar los widgets.
    fn home_customizer(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme;
        let mut list = self.settings.home_widgets.clone();
        let mut move_by: Option<(usize, isize)> = None;
        let mut toggle_visible: Option<usize> = None;
        let mut toggle_wide: Option<usize> = None;
        let mut reset = false;

        egui::Frame::new()
            .fill(theme.card_background)
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::i18n::tr("Personalizar Inicio")).size(11.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if appearance_chip(ui, crate::i18n::tr("Restablecer"), false, theme.accent, &theme).clicked()
                        {
                            reset = true;
                        }
                    });
                });
                ui.add_space(6.0);
                for (index, (widget, visible, wide)) in list.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if super::icon_button(
                            ui,
                            Icon::ArrowUp,
                            18.0,
                            theme.text_secondary,
                            false,
                        )
                        .a11y(crate::i18n::tr("Subir la tarjeta"))
                        .clicked()
                            && index > 0
                        {
                            move_by = Some((index, -1));
                        }
                        if super::icon_button(
                            ui,
                            Icon::ArrowDown,
                            18.0,
                            theme.text_secondary,
                            false,
                        )
                        .a11y(crate::i18n::tr("Bajar la tarjeta"))
                        .clicked()
                            && index + 1 < list.len()
                        {
                            move_by = Some((index, 1));
                        }
                        ui.add_space(4.0);
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                        paint_icon(ui.painter(), icon_rect, widget.icon(), theme.accent);
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(widget.title())
                                .size(10.5)
                                .color(if *visible {
                                    theme.text
                                } else {
                                    theme.text_secondary
                                }),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if appearance_chip(
                                ui,
                                if *wide { crate::i18n::tr("Completo") } else { crate::i18n::tr("Medio") },
                                *wide,
                                theme.accent,
                                &theme,
                            )
                            .clicked()
                            {
                                toggle_wide = Some(index);
                            }
                            ui.add_space(6.0);
                            if appearance_chip(
                                ui,
                                if *visible { crate::i18n::tr("Visible") } else { crate::i18n::tr("Oculto") },
                                *visible,
                                theme.accent.gamma_multiply(0.55),
                                &theme,
                            )
                            .clicked()
                            {
                                toggle_visible = Some(index);
                            }
                        });
                    });
                }
            });

        if reset {
            list = HomeWidget::ALL
                .iter()
                .map(|widget| (*widget, true, false))
                .collect();
        } else {
            if let Some(index) = toggle_visible {
                list[index].1 = !list[index].1;
            }
            if let Some(index) = toggle_wide {
                list[index].2 = !list[index].2;
            }
            if let Some((index, delta)) = move_by {
                let target = (index as isize + delta) as usize;
                list.swap(index, target);
                self.home_flash = Some((list[target].0, Instant::now()));
            }
        }

        if list != self.settings.home_widgets {
            self.settings.home_widgets = list;
            super::save_settings(&self.settings);
        }
    }

    /// Una tarjeta del tablero, con su cabecera y su contenido.
    fn home_card(
        &mut self,
        ui: &mut egui::Ui,
        widget: HomeWidget,
        width: f32,
        alpha: f32,
        actions: &mut Vec<Action>,
    ) {
        const HEIGHT: f32 = 238.0;
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.15));
        // Destello al reordenar: el widget movido se ilumina un instante.
        let flash = self
            .home_flash
            .filter(|(moved, at)| *moved == widget && at.elapsed().as_secs_f32() < 0.5)
            .map(|(_, at)| 1.0 - at.elapsed().as_secs_f32() / 0.5)
            .unwrap_or(0.0);
        if flash > 0.0 {
            ui.ctx().request_repaint();
        }

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            painter.rect_filled(rect, 16.0, with_alpha(self.theme.card_background, alpha));
            painter.rect_stroke(
                rect,
                16.0,
                egui::Stroke::new(
                    1.0_f32,
                    with_alpha(self.theme.accent, alpha * (0.05 + 0.15 * hover + 0.55 * flash)),
                ),
                egui::StrokeKind::Inside,
            );
        }

        let inner = rect.shrink2(Vec2::new(15.0, 12.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(Align::Min)),
            |ui| {
                ui.set_opacity(alpha);
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                    paint_icon(ui.painter(), icon_rect, widget.icon(), self.theme.accent);
                    ui.add_space(3.0);
                    ui.label(RichText::new(widget.title()).size(11.0).strong());
                    if let Some(view) = widget.view() {
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let link = ui.add(
                                egui::Label::new(
                                    RichText::new(crate::i18n::tr("Ver todo"))
                                        .size(9.0)
                                        .color(self.theme.text_secondary),
                                )
                                .sense(Sense::click()),
                            );
                            let link = link.a11y(crate::i18n::trf("Ver todo: {}", &[crate::i18n::Arg::Pos(&(widget.title()))]));
                            if link
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                actions.push(Action::SetView(view.clone()));
                            }
                        });
                    }
                });
                ui.add_space(8.0);
                self.home_body(ui, widget, actions);
            },
        );
    }

    /// Contenido de cada tipo de tarjeta.
    fn home_body(&mut self, ui: &mut egui::Ui, widget: HomeWidget, actions: &mut Vec<Action>) {
        let secondary = self.theme.text_secondary;
        match widget {
            HomeWidget::Continue => {
                // Lo que suena manda; en pausa se muestra la última escucha.
                let live_index = self.st.queue.get(self.st.queue_position).copied();
                let last_history = self.st.history.iter().rev().find_map(|(stamp, path)| {
                    self.st
                        .library
                        .iter()
                        .position(|entry| &entry.path == path)
                        .map(|index| (index, Some(*stamp)))
                });
                let source = if self.st.playing {
                    live_index.map(|index| (index, None::<i64>))
                } else {
                    last_history.or_else(|| live_index.map(|index| (index, None::<i64>)))
                };
                let current = source.and_then(|(index, stamp)| {
                    self.st.library.get(index).map(|entry| {
                        (
                            entry.title.clone(),
                            entry.artist.clone(),
                            entry.duration_secs,
                            entry.path.clone(),
                            stamp,
                            index,
                        )
                    })
                });
                match current {
                    Some((title, artist, secs, path, history_stamp, index)) => {
                        let thumb = self
                            .thumbs
                            .get(&path)
                            .and_then(|texture| texture.as_ref())
                            .map(|texture| texture.id());
                        let seed = path_seed(&path);
                        let elapsed = if history_stamp.is_some() {
                            0.0
                        } else {
                            self.st.elapsed()
                        };
                        let full = ui.available_width();
                        let text_width = (full - 88.0 - 14.0 - 56.0).max(110.0);
                        ui.horizontal(|ui| {
                            let (cover, _) =
                                ui.allocate_exact_size(Vec2::splat(88.0), Sense::hover());
                            draw_cover(ui.painter(), cover, thumb, seed, 13.0, &self.theme);
                            ui.add_space(14.0);
                            // Se reserva el ancho del botón para que en media
                            // tarjeta el play no quede fuera.
                            ui.allocate_ui_with_layout(
                                Vec2::new(text_width, 88.0),
                                egui::Layout::top_down(Align::Min),
                                |ui| {
                                    ui.label(RichText::new(title).size(14.0).strong());
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(if artist.is_empty() {
                                            crate::i18n::tr("Desconocido")
                                        } else {
                                            &artist
                                        })
                                        .size(9.5)
                                        .color(self.theme.text_secondary),
                                    );
                                    ui.add_space(12.0);
                                    let bar_width = ui.available_width().min(420.0);
                                    let (bar, _) = ui.allocate_exact_size(
                                        Vec2::new(bar_width, 4.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        bar,
                                        2.0,
                                        self.theme.card_background.gamma_multiply(1.6),
                                    );
                                    let filled = (bar.width()
                                        * (elapsed / secs.max(1.0)) as f32)
                                        .clamp(0.0, bar.width());
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(
                                            bar.min,
                                            Vec2::new(filled, bar.height()),
                                        ),
                                        2.0,
                                        self.theme.accent,
                                    );
                                    ui.add_space(5.0);
                                    let detail = match history_stamp {
                                        Some(stamp) => crate::i18n::trf("{} · última escucha", &[crate::i18n::Arg::Pos(&(ago_label(stamp)))]),
                                        None => format!(
                                            "{} / {}",
                                            fmt_time(elapsed),
                                            fmt_time(secs)
                                        ),
                                    };
                                    ui.label(
                                        RichText::new(detail)
                                            .size(8.5)
                                            .color(self.theme.text_secondary),
                                    );
                                },
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(Align::Center),
                                |ui| {
                                    if super::play_button(
                                        ui,
                                        self.st.playing,
                                        self.theme.accent,
                                        self.theme.background,
                                    )
                                    .a11y(if self.st.playing {
                                        crate::i18n::tr("Pausa")
                                    } else {
                                        crate::i18n::tr("Reproducir")
                                    })
                                    .clicked()
                                    {
                                        if self.st.playing {
                                            actions.push(Action::PlayPause);
                                        } else if history_stamp.is_some() {
                                            actions.push(Action::PlayLibrary(index));
                                        } else {
                                            actions.push(Action::PlayPause);
                                        }
                                    }
                                },
                            );
                        });

                        // Siguiente pista de la cola, para ocupar el ancho.
                        if self.st.playing {
                            if let Some(next) = self.st.entry_at(self.st.queue_position + 1) {
                            let next_title = next.title.clone();
                            let next_artist = if next.artist.is_empty() {
                                String::from(crate::i18n::tr("Desconocido"))
                            } else {
                                next.artist.clone()
                            };
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new(crate::i18n::tr("A CONTINUACIÓN"))
                                    .size(8.0)
                                    .strong()
                                    .color(secondary),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(crate::i18n::trf("{next_title} · {next_artist}", &[crate::i18n::Arg::Named("next_title", &(next_title)), crate::i18n::Arg::Named("next_artist", &(next_artist))]))
                                    .size(9.5)
                                    .color(self.theme.text),
                            );
                            }
                        }
                    }
                    None => {
                        ui.label(
                            RichText::new(crate::i18n::tr("Todavía no hay nada sonando."))
                                .size(9.5)
                                .color(secondary),
                        );
                        ui.add_space(10.0);
                        if appearance_chip(
                            ui,
                            crate::i18n::tr("Reproducir biblioteca"),
                            false,
                            self.theme.accent,
                            &self.theme,
                        )
                        .clicked()
                        {
                            actions.push(Action::PlayLibrary(0));
                        }
                    }
                }
            }
            HomeWidget::Recent => {
                let total = self.st.library.len();
                let rows: Vec<MiniTrack> = (0..total)
                    .rev()
                    .take(4)
                    .filter_map(|index| self.mini_of(index))
                    .collect();
                if rows.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr("Añade música y aparecerá aquí."))
                            .size(9.5)
                            .color(secondary),
                    );
                } else {
                    for row in &rows {
                        mini_track_row(ui, &self.theme, row, actions);
                    }
                }
            }
            HomeWidget::Top => {
                let mut ranked: Vec<(usize, u64)> = self
                    .st
                    .library
                    .iter()
                    .enumerate()
                    .map(|(index, entry)| {
                        let plays = self
                            .st
                            .plays
                            .get(&entry.path.to_string_lossy().into_owned())
                            .copied()
                            .unwrap_or(0);
                        (index, plays)
                    })
                    .filter(|(_, plays)| *plays > 0)
                    .collect();
                ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                if ranked.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr("Reproduce alguna canción y aquí saldrán tus favoritas."))
                            .size(9.5)
                            .color(secondary),
                    );
                } else {
                    for (index, _) in ranked.iter().take(4) {
                        if let Some(row) = self.mini_of(*index) {
                            mini_track_row(ui, &self.theme, &row, actions);
                        }
                    }
                }
            }
            HomeWidget::Playlists => {
                if self.playlists.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr("Crea una playlist desde el panel lateral."))
                            .size(9.5)
                            .color(secondary),
                    );
                } else {
                    for (index, playlist) in self.playlists.iter().take(4).enumerate() {
                        icon_row(
                            ui,
                            &self.theme,
                            Icon::Playlist,
                            &playlist.name,
                            &plural(playlist.paths.len(), crate::i18n::tr("pista"), crate::i18n::tr("pistas")),
                            Action::OpenPlaylist(index),
                            actions,
                        );
                    }
                }
            }
            HomeWidget::Albums => {
                let groups: Vec<(String, String, Vec<usize>)> =
                    self.album_groups().into_iter().take(4).collect();
                if groups.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr("Los álbumes de tu biblioteca aparecerán aquí."))
                            .size(9.5)
                            .color(secondary),
                    );
                } else {
                    let tile_width = (ui.available_width() - 8.0) / 2.0;
                    for (line, chunk) in groups.chunks(2).enumerate() {
                        if line > 0 {
                            ui.add_space(4.0);
                        }
                        ui.horizontal(|ui| {
                            for (position, (name, _artist, indices)) in chunk.iter().enumerate() {
                                if position > 0 {
                                    ui.add_space(8.0);
                                }
                                let thumb = self.thumb_of(indices);
                                let seed = self.seed_of(indices);
                                album_tile(
                                    ui,
                                    &self.theme,
                                    tile_width,
                                    name,
                                    thumb,
                                    seed,
                                    actions,
                                );
                            }
                        });
                    }
                }
            }
            HomeWidget::Artists => {
                let groups: Vec<(String, Vec<usize>)> =
                    self.artist_groups().into_iter().take(4).collect();
                if groups.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr("Los artistas de tu biblioteca aparecerán aquí."))
                            .size(9.5)
                            .color(secondary),
                    );
                } else {
                    for (name, indices) in &groups {
                        icon_row(
                            ui,
                            &self.theme,
                            Icon::Person,
                            name,
                            &crate::i18n::trf("{} canción{}", &[crate::i18n::Arg::Pos(&(indices.len())), crate::i18n::Arg::Pos(&(if indices.len() == 1 { "" } else { "es" }))]),
                            Action::SetView(View::Artist(name.clone())),
                            actions,
                        );
                    }
                }
            }
            HomeWidget::Stats => {
                let tracks = self.st.library.len() as u64;
                let mut names: Vec<&str> = Vec::new();
                for entry in &self.st.library {
                    let artist = entry.artist.trim();
                    if !artist.is_empty() && !names.iter().any(|known| *known == artist) {
                        names.push(artist);
                    }
                }
                let plays: u64 = self.st.plays.values().copied().sum();
                let listened: u64 = self.st.listen_secs.values().copied().sum();
                // Los números suben desde cero al entrar en Inicio.
                let elapsed = self
                    .home_anim_at
                    .map(|at| at.elapsed().as_secs_f32())
                    .unwrap_or(1.0);
                let factor = ease_out((elapsed / 0.55).clamp(0.0, 1.0));
                let shown = |value: u64| format!("{}", (value as f32 * factor).round() as u64);
                let width = ui.available_width() / 2.0;
                ui.horizontal(|ui| {
                    stat_block(ui, &self.theme, &shown(tracks), crate::i18n::tr("canciones"), width);
                    stat_block(
                        ui,
                        &self.theme,
                        &shown(names.len() as u64),
                        crate::i18n::tr("artistas"),
                        width,
                    );
                });
                ui.horizontal(|ui| {
                    stat_block(
                        ui,
                        &self.theme,
                        &shown(plays),
                        crate::i18n::tr("reproducciones"),
                        width,
                    );
                    stat_block(
                        ui,
                        &self.theme,
                        &fmt_listen((listened as f32 * factor) as u64),
                        crate::i18n::tr("tiempo escuchado"),
                        width,
                    );
                });
            }
            HomeWidget::Queue => {
                if self.st.queue.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr("La cola está vacía."))
                            .size(9.5)
                            .color(secondary),
                    );
                } else {
                    let start = self
                        .st
                        .queue_position
                        .min(self.st.queue.len().saturating_sub(1));
                    let rows: Vec<MiniTrack> = (start..self.st.queue.len())
                        .take(4)
                        .filter_map(|position| {
                            let entry = self.st.entry_at(position)?;
                            Some(MiniTrack {
                                title: entry.title.clone(),
                                artist: if entry.artist.is_empty() {
                                    String::from(crate::i18n::tr("Desconocido"))
                                } else {
                                    entry.artist.clone()
                                },
                                secs: entry.duration_secs,
                                thumb: self
                                    .thumbs
                                    .get(&entry.path)
                                    .and_then(|texture| texture.as_ref())
                                    .map(|texture| texture.id()),
                                seed: path_seed(&entry.path),
                                action: Action::Select(position),
                            })
                        })
                        .collect();
                    for row in &rows {
                        mini_track_row(ui, &self.theme, row, actions);
                    }
                }
            }
            HomeWidget::Search if super::yt::AVAILABLE => {
                ui.label(
                    RichText::new(crate::i18n::tr("Busca en YouTube Music sin salir de Inicio."))
                        .size(9.0)
                        .color(secondary),
                );
                ui.add_space(6.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.home_search)
                        .hint_text(crate::i18n::tr("Canción, artista o enlace"))
                        .desired_width(f32::INFINITY)
                        .font(FontId::proportional(10.5)),
                );
                let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                let clicked = appearance_chip(
                    ui,
                    crate::i18n::tr("Buscar en YouTube"),
                    false,
                    self.theme.accent,
                    &self.theme,
                )
                .clicked();
                if clicked || entered {
                    self.search_input = self.home_search.clone();
                    actions.push(Action::SetView(View::YouTube));
                    actions.push(Action::SearchYt);
                }
            }
            // Sin YouTube Music en móvil, la tarjeta de búsqueda no se dibuja.
            HomeWidget::Search => {}
        }
    }

    /// Datos compactos de una pista de la biblioteca.
    fn mini_of(&self, index: usize) -> Option<MiniTrack> {
        let entry = self.st.library.get(index)?;
        Some(MiniTrack {
            title: entry.title.clone(),
            artist: if entry.artist.is_empty() {
                String::from(crate::i18n::tr("Desconocido"))
            } else {
                entry.artist.clone()
            },
            secs: entry.duration_secs,
            thumb: self
                .thumbs
                .get(&entry.path)
                .and_then(|texture| texture.as_ref())
                .map(|texture| texture.id()),
            seed: path_seed(&entry.path),
            action: Action::PlayLibrary(index),
        })
    }

    /// Historial: última reproducción de cada pista, de más reciente a más
    /// antigua.
    fn ui_history(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let mut rows: Vec<TrackRow> = Vec::new();
        let mut first_index = 0;
        let mut seen: Vec<&Path> = Vec::new();
        for (_stamp, path) in self.st.history.iter().rev() {
            if seen.iter().any(|known| *known == path.as_path()) {
                continue;
            }
            seen.push(path.as_path());
            let Some(index) = self
                .st
                .library
                .iter()
                .position(|entry| &entry.path == path)
            else {
                continue;
            };
            if let Some(mut row) = self.row_of(index) {
                if rows.is_empty() {
                    first_index = index;
                }
                row.remove = None;
                rows.push(row);
            }
            if rows.len() >= 200 {
                break;
            }
        }

        let total = rows.len();
        let cover = rows.first().and_then(|row| row.thumb);
        let seed = rows.first().map(|row| row.seed).unwrap_or(3);
        let subtitle = if total == 0 {
            String::from(crate::i18n::tr("Aún no has reproducido nada"))
        } else {
            crate::i18n::trf("{} · últimas escuchas", &[crate::i18n::Arg::Pos(&(plural(total, crate::i18n::tr("pista"), crate::i18n::tr("pistas"))))])
        };
        self.hero(
            ui,
            crate::i18n::tr("HISTORIAL"),
            crate::i18n::tr("Historial"),
            &subtitle,
            cover,
            seed,
            move || Action::PlayLibrary(first_index),
            total > 0,
            actions,
        );

        if rows.is_empty() {
            ui.label(
                RichText::new(crate::i18n::tr("Reproduce una canción y aquí quedará su última escucha."))
                    .size(11.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }

        self.track_list(ui, &rows, actions);
    }

    fn ui_library(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let rows = self.library_rows_cached().to_vec();
        let total: f64 = self.st.library.iter().map(|entry| entry.duration_secs).sum();
        let cover = self
            .st
            .library
            .iter()
            .find_map(|entry| self.thumbs.get(&entry.path).and_then(|t| t.as_ref()).map(|t| t.id()));
        let seed = self
            .st
            .library
            .first()
            .map(|entry| path_seed(&entry.path))
            .unwrap_or(11);

        let first = rows.first().and_then(|row| match row.target {
            RowTarget::Library(index) => Some(index),
            _ => None,
        });

        let subtitle = format!(
            "{} · {}",
            plural(self.st.library.len(), crate::i18n::tr("canción"), crate::i18n::tr("canciones")),
            fmt_time(total)
        );
        let title = if self.filter.trim().is_empty() {
            crate::i18n::tr("Mi música")
        } else {
            crate::i18n::tr("Resultados")
        };

        let enabled = first.is_some();
        let first_index = first.unwrap_or(0);
        self.hero(
            ui,
            crate::i18n::tr("BIBLIOTECA"),
            title,
            &subtitle,
            cover,
            seed,
            || Action::PlayLibrary(first_index),
            enabled,
            actions,
        );

        if self.st.library.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(crate::i18n::tr("Todavía no hay canciones guardadas."))
                        .size(13.0)
                        .color(self.theme.text_secondary),
                );
                ui.add_space(10.0);
                if accent_button(ui, crate::i18n::tr("Escanear carpetas"), &self.theme).clicked() {
                    actions.push(Action::ScanDefault);
                }
            });
            return;
        }

        if rows.is_empty() {
            ui.label(
                RichText::new(crate::i18n::tr("Ninguna canción coincide con la búsqueda."))
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }

        // Ordenación de la biblioteca, sobre tarjeta para leerse sobre la foto.
        egui::Frame::new()
            .fill(self.theme.card_background)
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Ordenar:")
                            .size(10.0)
                            .color(self.theme.text_secondary),
                    );
                    for (mode, label) in [(0u8, crate::i18n::tr("Título")), (1, crate::i18n::tr("Artista")), (2, crate::i18n::tr("Álbum")), (3, crate::i18n::tr("Duración"))] {
                        let selected = self.sort_mode == mode;
                        if appearance_chip(ui, label, selected, self.theme.accent, &self.theme)
                            .clicked()
                        {
                            actions.push(Action::SetSortMode(mode));
                        }
                    }
                });
            });
        ui.add_space(4.0);
        self.track_list(ui, &rows, actions);
    }

    fn ui_playlist(&mut self, ui: &mut egui::Ui, index: usize, actions: &mut Vec<Action>) {
        let Some(playlist) = self.playlists.get(index).cloned() else {
            self.view = View::Library;
            return;
        };

        let mut rows = Vec::new();
        let mut total = 0.0;
        let needle = self.search_needle();
        for (track, path) in playlist.paths.iter().enumerate() {
            if let Some(lib_idx) = self.st.library.iter().position(|e| &e.path == path) {
                if let Some(entry) = self.st.library.get(lib_idx) {
                    if !matches_filter(&needle, entry) {
                        continue;
                    }
                    total += entry.duration_secs;
                    rows.push(TrackRow {
                        title: entry.title.clone(),
                        artist: if entry.artist.is_empty() {
                            String::from(crate::i18n::tr("Desconocido"))
                        } else {
                            entry.artist.clone()
                        },
                        album: entry.album.clone(),
                        secs: entry.duration_secs,
                        thumb: self
                            .thumbs
                            .get(&entry.path)
                            .and_then(|t| t.as_ref())
                            .map(|t| t.id()),
                        seed: path_seed(&entry.path),
                        lib_idx: Some(lib_idx),
                        target: RowTarget::Playlist(index, track),
                        queue_pos: None,
                        remove: Some(Action::RemovePlaylistTrack(index, track)),
                    });
                }
            }
        }

        let cover = rows.first().and_then(|row| row.thumb);
        let subtitle = format!(
            "{} · {}",
            plural(rows.len(), crate::i18n::tr("pista"), crate::i18n::tr("pistas")),
            fmt_time(total)
        );
        let enabled = !rows.is_empty();
        if ui
            .horizontal(|ui| {
                let mut clicked = false;
                if danger_chip(ui, crate::i18n::tr("Eliminar playlist")).clicked() {
                    clicked = true;
                }
                clicked
            })
            .inner
        {
            self.confirm = Some(Confirm {
                title: String::from(crate::i18n::tr("Eliminar playlist")),
                body: crate::i18n::trf("Se eliminará la playlist «{}». Las canciones siguen en tu biblioteca y en el disco.", &[crate::i18n::Arg::Pos(&(playlist.name))]),
                action: Action::DeletePlaylist(index),
            });
        }
        ui.add_space(6.0);
        self.hero(
            ui,
            "PLAYLIST",
            &playlist.name,
            &subtitle,
            cover,
            text_seed(&playlist.name),
            || Action::PlayPlaylist(index),
            enabled,
            actions,
        );

        if rows.is_empty() {
            let text = if self.filter.trim().is_empty() {
                crate::i18n::tr("Esta playlist está vacía. Añade canciones desde la Biblioteca con el botón + de cada fila.")
            } else {
                crate::i18n::tr("Ninguna pista coincide con la búsqueda.")
            };
            ui.label(
                RichText::new(text)
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }

        self.track_list(ui, &rows, actions);
    }

    fn ui_queue(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let rows = self.queue_rows();
        let total: f64 = rows.iter().map(|row| row.secs).sum();

        let cover = self.st.cover.as_ref().map(|texture| texture.id());
        let subtitle = format!(
            "{} · {}",
            plural(rows.len(), crate::i18n::tr("pista"), crate::i18n::tr("pistas")),
            fmt_time(total)
        );
        let enabled = !rows.is_empty();
        self.hero_compact(
            ui,
            crate::i18n::tr("COLA DE REPRODUCCIÓN"),
            crate::i18n::tr("Lo que sigue"),
            &subtitle,
            cover,
            rows.first().map(|row| row.seed).unwrap_or(5),
            || Action::Select(0),
            enabled,
            actions,
        );

        if rows.is_empty() {
            let text = if self.filter.trim().is_empty() {
                crate::i18n::tr("La cola está vacía.")
            } else {
                crate::i18n::tr("Ninguna pista coincide con la búsqueda.")
            };
            ui.label(
                RichText::new(text)
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }

        // En estrecho (móvil) la fila no cabe: el campo se lleva todo el ancho,
        // los botones pasan a una fila propia y la ayuda larga desaparece.
        let narrow = ui.available_width() < 600.0;
        egui::Frame::new()
            .fill(self.theme.card_background)
            .stroke(egui::Stroke::new(
                1.0_f32,
                self.theme.text.gamma_multiply(0.20),
            ))
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.m3u_input)
                        .hint_text(crate::i18n::tr("Ruta de la lista (.m3u)…"))
                        .desired_width(f32::INFINITY)
                        .frame(false),
                );
            });
        ui.horizontal_wrapped(|ui| {
            if appearance_chip(ui, crate::i18n::tr("Guardar M3U"), false, self.theme.accent, &self.theme).clicked() {
                actions.push(Action::ExportM3u(self.m3u_input.clone()));
            }
            if appearance_chip(ui, crate::i18n::tr("Añadir M3U"), false, self.theme.accent, &self.theme).clicked() {
                actions.push(Action::ImportM3u(self.m3u_input.clone()));
            }
            if danger_chip(ui, crate::i18n::tr("Vaciar cola")).clicked() {
                actions.push(Action::ClearQueue);
            }
        });
        if !narrow {
            // La ayuda va sobre una tarjeta para que se lea aunque el fondo
            // de la app sea una imagen clara o con mucho detalle.
            egui::Frame::new()
                .fill(self.theme.card_background)
                .corner_radius(egui::CornerRadius::same(9))
                .inner_margin(egui::Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(
                            crate::i18n::tr("«Guardar M3U» exporta la cola; «Añadir M3U» suma a la cola las pistas de una lista (también vale .m3u8)."),
                        )
                        .size(10.0)
                        .color(self.theme.text_secondary),
                    );
                    ui.label(
                        RichText::new(
                            crate::i18n::tr("En cada fila, el primer botón fija la pista como siguiente, ↑ ↓ la mueven y ✕ la quita. También puedes arrastrarlas."),
                        )
                        .size(10.0)
                        .color(self.theme.text_secondary),
                    );
                });
        }
        ui.add_space(8.0);
        self.track_list(ui, &rows, actions);
    }

    /// Filas de la cola, ya filtradas por la búsqueda. Se comparten entre la
    /// vista de escritorio y la de «Ahora suena» del móvil.
    fn queue_rows(&self) -> Vec<TrackRow> {
        let mut rows = Vec::new();
        let needle = self.search_needle();
        for (position, &lib_idx) in self.st.queue.clone().iter().enumerate() {
            if let Some(entry) = self.st.library.get(lib_idx) {
                if !matches_filter(&needle, entry) {
                    continue;
                }
                rows.push(TrackRow {
                    title: entry.title.clone(),
                    artist: if entry.artist.is_empty() {
                        String::from(crate::i18n::tr("Desconocido"))
                    } else {
                        entry.artist.clone()
                    },
                    album: entry.album.clone(),
                    secs: entry.duration_secs,
                    thumb: self
                        .thumbs
                        .get(&entry.path)
                        .and_then(|t| t.as_ref())
                        .map(|t| t.id()),
                    seed: path_seed(&entry.path),
                    lib_idx: Some(lib_idx),
                    target: RowTarget::Queue(position),
                    queue_pos: Some(position),
                    remove: None,
                });
            }
        }
        rows
    }

    fn ui_youtube(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let subtitle = if self.yt_ok {
            crate::i18n::tr("Busca o pega un enlace para descargar canciones")
        } else {
            crate::i18n::tr("yt-dlp no está instalado: no se puede buscar")
        };
        self.hero(
            ui,
            crate::i18n::tr("YOUTUBE MUSIC"),
            crate::i18n::tr("Buscar y descargar"),
            subtitle,
            None,
            23,
            || Action::SearchYt,
            self.yt_ok && !self.search_input.trim().is_empty(),
            actions,
        );

        // Estado de yt-dlp y botón para actualizarlo o instalarlo, en tarjeta.
        egui::Frame::new()
            .fill(self.theme.card_background)
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let source = if self.yt_managed {
                        crate::i18n::tr("copia de APOLO")
                    } else {
                        crate::i18n::tr("sistema")
                    };
                    let text = if self.yt_updating {
                        String::from(crate::i18n::tr("Actualizando yt-dlp…"))
                    } else if self.yt_ok {
                        match &self.yt_version {
                            Some(version) => crate::i18n::trf("yt-dlp {version} · {source}", &[crate::i18n::Arg::Named("version", &(version)), crate::i18n::Arg::Named("source", &(source))]),
                            None => String::from(crate::i18n::tr("yt-dlp disponible")),
                        }
                    } else {
                        String::from(crate::i18n::tr("yt-dlp no está instalado"))
                    };
                    ui.label(
                        RichText::new(text)
                            .size(11.5)
                            .color(self.theme.text_secondary),
                    );
                    let label = if self.yt_ok && self.yt_managed {
                        crate::i18n::tr("Actualizar")
                    } else {
                        crate::i18n::tr("Descargar yt-dlp")
                    };
                    if !self.yt_updating
                        && ui
                            .small_button(label)
                            .on_hover_text(
                                crate::i18n::tr("APOLO puede usar y actualizar su propia copia en la caché, sin sudo."),
                            )
                            .clicked()
                    {
                        actions.push(Action::UpdateYtdlp);
                    }
                });
            });

        if !self.yt_ok {
            ui.label(
                RichText::new(crate::i18n::tr(
                    "Sin yt-dlp no se puede buscar ni descargar. «Descargar yt-dlp» trae una copia propia sin sudo; también vale el yt-dlp del PATH.",
                ))
                .size(12.0)
                .color(self.theme.text_secondary),
            );
            return;
        }

        ui.horizontal(|ui| {
            let width = (ui.available_width() - 190.0).max(160.0);
            egui::Frame::new()
                .fill(self.theme.card_background)
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    self.theme.text.gamma_multiply(0.20),
                ))
                .corner_radius(egui::CornerRadius::same(9))
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                        paint_icon(ui.painter(), rect, Icon::Search, self.theme.text_secondary);
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.search_input)
                                .hint_text(crate::i18n::tr("Canción o artista…"))
                                .desired_width(width)
                                .frame(false),
                        );
                        let enter = response.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if enter {
                            actions.push(Action::SearchYt);
                        }
                    });
                });
            if !self.search_input.trim().is_empty()
                && accent_button(ui, crate::i18n::tr("Buscar"), &self.theme).clicked()
            {
                actions.push(Action::SearchYt);
            }
            if self.searching() {
                ui.spinner();
            }
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 190.0).max(160.0);
            egui::Frame::new()
                .fill(self.theme.card_background)
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    self.theme.text.gamma_multiply(0.20),
                ))
                .corner_radius(egui::CornerRadius::same(9))
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.import_input)
                            .hint_text(crate::i18n::tr("Enlace de playlist o álbum…"))
                            .desired_width(width)
                            .frame(false),
                    );
                });
            let can_import = self.import_rx.is_none() && !self.import_input.trim().is_empty();
            if can_import && accent_button(ui, crate::i18n::tr("Importar"), &self.theme).clicked() {
                actions.push(Action::ImportYt);
            }
            if self.import_rx.is_some() {
                ui.spinner();
                ui.label(
                    RichText::new(format!(
                        "{}/{}",
                        self.import_done, self.import_total
                    ))
                    .size(10.5)
                    .color(self.theme.text_secondary),
                );
                if appearance_chip(ui, crate::i18n::tr("Cancelar"), false, self.theme.accent, &self.theme).clicked()
                {
                    actions.push(Action::CancelImport);
                }
            }
        });

        // Descargas en curso y en espera, para saber qué se está bajando.
        if let Some(current) = self.downloading.clone() {
            let pending = self.download_queue.len();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(crate::i18n::trf("Descargando «{}»…", &[crate::i18n::Arg::Pos(&(current.title))]))
                        .size(11.0)
                        .color(self.theme.accent),
                );
                if pending > 0 {
                    ui.label(
                        RichText::new(crate::i18n::trf("· {pending} en espera", &[crate::i18n::Arg::Named("pending", &(pending))]))
                            .size(10.5)
                            .color(self.theme.text_secondary),
                    );
                }
            });
            for result in self.download_queue.iter().take(4) {
                ui.label(
                    RichText::new(format!("• {}", result.title))
                        .size(10.5)
                        .color(self.theme.text_secondary),
                );
            }
            if pending > 4 {
                ui.label(
                    RichText::new(crate::i18n::trf("• y {} más en espera", &[crate::i18n::Arg::Pos(&(pending - 4))]))
                        .size(10.5)
                        .color(self.theme.text_secondary),
                );
            }
        }

        ui.add_space(12.0);

        if self.search_results.is_empty() {
            egui::Frame::new()
                .fill(self.theme.card_background)
                .corner_radius(egui::CornerRadius::same(9))
                .inner_margin(egui::Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(crate::i18n::tr("Los resultados de búsqueda aparecerán aquí."))
                            .size(11.5)
                            .color(self.theme.text_secondary),
                    );
                });
            return;
        }

        let rows: Vec<TrackRow> = self
            .search_results
            .iter()
            .enumerate()
            .map(|(index, result)| TrackRow {
                title: result.title.clone(),
                artist: if result.channel.is_empty() {
                    String::from("YouTube")
                } else {
                    result.channel.clone()
                },
                album: String::new(),
                secs: result.duration_secs,
                thumb: None,
                seed: text_seed(&result.id),
                lib_idx: None,
                target: RowTarget::Yt(index),
                queue_pos: None,
                remove: None,
            })
            .collect();

        self.track_list(ui, &rows, actions);
    }

    // -- Lista de pistas -----------------------------------------------------

    /// Texto del buscador listo para comparar (minúsculas y sin tildes).
    fn search_needle(&self) -> String {
        normalize(self.filter.trim())
    }

    fn library_rows(&self) -> Vec<TrackRow> {
        let needle = self.search_needle();
        let mut indices: Vec<usize> = self
            .st
            .library
            .iter()
            .enumerate()
            .filter(|(_, entry)| matches_filter(&needle, entry))
            .map(|(index, _)| index)
            .collect();
        // Ordenación según el criterio elegido.
        indices.sort_by(|&a, &b| {
            let ea = &self.st.library[a];
            let eb = &self.st.library[b];
            match self.sort_mode {
                1 => ea.artist.to_lowercase().cmp(&eb.artist.to_lowercase()),
                2 => ea.album.to_lowercase().cmp(&eb.album.to_lowercase()),
                3 => ea
                    .duration_secs
                    .partial_cmp(&eb.duration_secs)
                    .unwrap_or(std::cmp::Ordering::Equal),
                _ => ea.title.to_lowercase().cmp(&eb.title.to_lowercase()),
            }
        });
        indices
            .into_iter()
            .map(|index| {
                let entry = &self.st.library[index];
                TrackRow {
                    title: entry.title.clone(),
                    artist: if entry.artist.is_empty() {
                        String::from(crate::i18n::tr("Desconocido"))
                    } else {
                        entry.artist.clone()
                    },
                    album: entry.album.clone(),
                    secs: entry.duration_secs,
                    thumb: self
                        .thumbs
                        .get(&entry.path)
                        .and_then(|t| t.as_ref())
                        .map(|t| t.id()),
                    seed: path_seed(&entry.path),
                    lib_idx: Some(index),
                    target: RowTarget::Library(index),
                    queue_pos: None,
                    remove: Some(Action::RemoveFromLibrary(index)),
                }
            })
            .collect()
    }

    /// Filas de la biblioteca con caché: se recalculan solo si cambia la
    /// biblioteca, el filtro, el criterio de ordenación o el número de miniaturas.
    fn library_rows_cached(&mut self) -> &[TrackRow] {
        let key = (
            self.st.library.len(),
            self.filter.clone(),
            self.sort_mode,
            self.thumbs.len(),
        );
        let needs_rebuild = self
            .library_rows_cache
            .as_ref()
            .map(|(cached_key, _)| cached_key != &key)
            .unwrap_or(true);
        if needs_rebuild {
            let rows = self.library_rows();
            self.library_rows_cache = Some((key, rows));
        }
        &self.library_rows_cache.as_ref().unwrap().1
    }

    fn ui_favorites(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Reutiliza la lista de la biblioteca (búsqueda + ordenación) y filtra
        // por favoritos, evitando duplicar el mapeo a TrackRow.
        let rows: Vec<TrackRow> = self
            .library_rows_cached()
            .to_vec()
            .into_iter()
            .filter(|row| {
                row.lib_idx
                    .map(|index| self.favorites.contains(&self.st.library[index].path))
                    .unwrap_or(false)
            })
            .collect();
        if rows.is_empty() {
            ui.add_space(20.0);
            egui::Frame::new()
                .fill(self.theme.card_background)
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::tr("Aún no hay favoritos."))
                                .size(13.0)
                                .color(self.theme.text),
                        );
                        ui.label(
                            RichText::new(crate::i18n::tr("Marca una pista con la estrella para verla aquí."))
                                .size(11.0)
                                .color(self.theme.text_secondary),
                        );
                    });
                });
            return;
        }
        self.track_list(ui, &rows, actions);
    }

    // -- Álbumes y artistas --------------------------------------------------

    /// Agrupa la biblioteca por álbum; el nombre del grupo es también su clave.
    fn album_groups(&self) -> Vec<(String, String, Vec<usize>)> {
        let mut groups: Vec<(String, String, Vec<usize>)> = Vec::new();
        for (index, entry) in self.st.library.iter().enumerate() {
            let album = album_label(entry);
            let artist = if entry.artist.trim().is_empty() {
                String::from(crate::i18n::tr("Desconocido"))
            } else {
                entry.artist.trim().to_string()
            };
            match groups.iter_mut().find(|(name, _, _)| *name == album) {
                Some((_, _, indices)) => indices.push(index),
                None => groups.push((album, artist, vec![index])),
            }
        }
        for (_, _, indices) in groups.iter_mut() {
            indices.sort_by(|&a, &b| {
                self.st.library[a]
                    .title
                    .to_lowercase()
                    .cmp(&self.st.library[b].title.to_lowercase())
            });
        }
        groups.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        let needle = self.search_needle();
        groups.retain(|(name, artist, indices)| {
            needle.is_empty()
                || normalize(name).contains(&needle)
                || normalize(artist).contains(&needle)
                || indices
                    .iter()
                    .any(|&index| self.st.library.get(index).is_some_and(|e| matches_filter(&needle, e)))
        });
        groups
    }

    /// Agrupa la biblioteca por artista, de más a menos canciones.
    fn artist_groups(&self) -> Vec<(String, Vec<usize>)> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (index, entry) in self.st.library.iter().enumerate() {
            let artist = if entry.artist.trim().is_empty() {
                String::from(crate::i18n::tr("Desconocido"))
            } else {
                entry.artist.trim().to_string()
            };
            match groups.iter_mut().find(|(name, _)| *name == artist) {
                Some((_, indices)) => indices.push(index),
                None => groups.push((artist, vec![index])),
            }
        }
        groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        let needle = self.search_needle();
        groups.retain(|(name, indices)| {
            needle.is_empty()
                || normalize(name).contains(&needle)
                || indices
                    .iter()
                    .any(|&index| self.st.library.get(index).is_some_and(|e| matches_filter(&needle, e)))
        });
        groups
    }

    /// Fila de lista de una pista de la biblioteca.
    fn row_of(&self, index: usize) -> Option<TrackRow> {
        let entry = self.st.library.get(index)?;
        Some(TrackRow {
            title: entry.title.clone(),
            artist: if entry.artist.is_empty() {
                String::from(crate::i18n::tr("Desconocido"))
            } else {
                entry.artist.clone()
            },
            album: entry.album.clone(),
            secs: entry.duration_secs,
            thumb: self
                .thumbs
                .get(&entry.path)
                .and_then(|texture| texture.as_ref())
                .map(|texture| texture.id()),
            seed: path_seed(&entry.path),
            lib_idx: Some(index),
            target: RowTarget::Library(index),
            queue_pos: None,
            remove: Some(Action::RemoveFromLibrary(index)),
        })
    }

    /// Filas de lista para una selección de índices de la biblioteca.
    fn rows_for(&self, indices: &[usize]) -> Vec<TrackRow> {
        let needle = self.search_needle();
        indices
            .iter()
            .filter_map(|&index| {
                let entry = self.st.library.get(index)?;
                if !matches_filter(&needle, entry) {
                    return None;
                }
                self.row_of(index)
            })
            .collect()
    }

    fn thumb_of(&self, indices: &[usize]) -> Option<egui::TextureId> {
        indices
            .first()
            .and_then(|&index| self.st.library.get(index))
            .and_then(|entry| self.thumbs.get(&entry.path))
            .and_then(|texture| texture.as_ref())
            .map(|texture| texture.id())
    }

    fn seed_of(&self, indices: &[usize]) -> u64 {
        indices
            .first()
            .and_then(|&index| self.st.library.get(index))
            .map(|entry| path_seed(&entry.path))
            .unwrap_or(9)
    }

    /// Rejilla de portadas (álbumes o artistas).
    fn groups_grid(
        &self,
        ui: &mut egui::Ui,
        items: &[(String, String, Vec<usize>)],
        is_album: bool,
        actions: &mut Vec<Action>,
    ) {
        let width = ui.available_width();
        let gap = 14.0;
        let columns = (((width + gap) / 172.0).floor() as usize).clamp(2, 6);
        let card_width = ((width - gap * (columns as f32 - 1.0)) / columns as f32)
            .floor()
            .max(110.0);

        for chunk in items.chunks(columns) {
            ui.horizontal(|ui| {
                for (name, subtitle, indices) in chunk {
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(card_width, card_width + 40.0),
                        Sense::click(),
                    );
                    let response = response.a11y(crate::i18n::trf("{} {name}, {subtitle}", &[crate::i18n::Arg::Pos(&(if is_album { crate::i18n::tr("Álbum") } else { crate::i18n::tr("Artista") })), crate::i18n::Arg::Named("name", &(name)), crate::i18n::Arg::Named("subtitle", &(subtitle))]));
                    focus_ring(ui, rect, &response, self.theme.accent, 12.0);
                    let hover = ui
                        .ctx()
                        .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.12));

                    if ui.is_rect_visible(rect) {
                        let painter = ui.painter();
                        if hover > 0.01 {
                            painter.rect_filled(
                                rect,
                                12.0,
                                self.theme.card_background.gamma_multiply(0.85 * hover),
                            );
                        }
                        let cover_rect = Rect::from_min_size(
                            rect.min + Vec2::splat(8.0),
                            Vec2::splat((card_width - 16.0).max(10.0)),
                        );
                        draw_cover(
                            painter,
                            cover_rect,
                            self.thumb_of(indices),
                            self.seed_of(indices),
                            10.0,
                            &self.theme,
                        );
                        if hover > 0.05 {
                            let center = egui::pos2(
                                cover_rect.right() - 20.0,
                                cover_rect.bottom() - 20.0,
                            );
                            painter.circle_filled(
                                center,
                                14.0,
                                self.theme.accent.gamma_multiply(0.55 + 0.45 * hover),
                            );
                            paint_icon(
                                painter,
                                Rect::from_center_size(center, Vec2::splat(12.0)),
                                Icon::Play,
                                Color32::WHITE,
                            );
                        }
                        let clip = Rect::from_min_max(
                            egui::pos2(rect.left() + 8.0, cover_rect.bottom() + 2.0),
                            egui::pos2(rect.right() - 8.0, rect.bottom()),
                        );
                        let text_painter = painter.with_clip_rect(clip);
                        text_painter.text(
                            egui::pos2(rect.left() + 8.0, rect.bottom() - 21.0),
                            Align2::LEFT_CENTER,
                            name,
                            FontId::proportional(11.5),
                            self.theme.text,
                        );
                        text_painter.text(
                            egui::pos2(rect.left() + 8.0, rect.bottom() - 9.0),
                            Align2::LEFT_CENTER,
                            subtitle,
                            FontId::proportional(9.5),
                            self.theme.text_secondary,
                        );
                    }

                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.push(Action::SetView(if is_album {
                            View::Album(name.clone())
                        } else {
                            View::Artist(name.clone())
                        }));
                    }
                }
            });
            ui.add_space(12.0);
        }
    }

    fn ui_albums(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let groups = self.album_groups();
        let total_secs: f64 = self.st.library.iter().map(|entry| entry.duration_secs).sum();
        let all: Vec<usize> = groups.iter().flat_map(|(_, _, indices)| indices.clone()).collect();
        let cover = groups.first().map(|(_, _, indices)| self.thumb_of(indices)).unwrap_or(None);
        let seed = groups.first().map(|(_, _, indices)| self.seed_of(indices)).unwrap_or(9);
        let enabled = !self.st.library.is_empty();
        self.hero(
            ui,
            crate::i18n::tr("ÁLBUMES"),
            crate::i18n::tr("Tus álbumes"),
            &format!(
                "{} · {}",
                plural(groups.len(), crate::i18n::tr("álbum"), crate::i18n::tr("álbumes")),
                fmt_time(total_secs)
            ),
            cover,
            seed,
            || Action::PlayCollection(all.clone()),
            enabled,
            actions,
        );

        if groups.is_empty() {
            ui.label(
                RichText::new(crate::i18n::tr("Añade música para ver tus álbumes agrupados."))
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }
        self.groups_grid(ui, &groups, true, actions);
    }

    fn ui_artists(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let groups: Vec<(String, String, Vec<usize>)> = self
            .artist_groups()
            .into_iter()
            .map(|(name, indices)| {
                let subtitle = plural(indices.len(), crate::i18n::tr("canción"), crate::i18n::tr("canciones"));
                (name, subtitle, indices)
            })
            .collect();
        let all: Vec<usize> = groups.iter().flat_map(|(_, _, indices)| indices.clone()).collect();
        let cover = groups.first().map(|(_, _, indices)| self.thumb_of(indices)).unwrap_or(None);
        let seed = groups.first().map(|(_, _, indices)| self.seed_of(indices)).unwrap_or(13);
        let enabled = !self.st.library.is_empty();
        self.hero(
            ui,
            crate::i18n::tr("ARTISTAS"),
            crate::i18n::tr("Tus artistas"),
            &plural(
                groups.len(),
                crate::i18n::tr("artista"),
                crate::i18n::tr("artistas"),
            ),
            cover,
            seed,
            || Action::PlayCollection(all.clone()),
            enabled,
            actions,
        );

        if groups.is_empty() {
            ui.label(
                RichText::new(crate::i18n::tr("Añade música para ver tus artistas."))
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }
        self.groups_grid(ui, &groups, false, actions);
    }

    fn ui_album_detail(&mut self, ui: &mut egui::Ui, album: &str, actions: &mut Vec<Action>) {
        let mut remove_album = false;
        ui.horizontal(|ui| {
            if appearance_chip(
                ui,
                crate::i18n::tr("‹ Volver a álbumes"),
                false,
                self.theme.text,
                &self.theme,
            )
            .clicked()
            {
                actions.push(Action::SetView(View::Albums));
            }
            if danger_chip(ui, crate::i18n::tr("Quitar álbum")).clicked() {
                remove_album = true;
            }
        });
        if remove_album {
            self.confirm = Some(Confirm {
                title: String::from(crate::i18n::tr("Quitar álbum")),
                body: crate::i18n::trf("Se quitarán del catálogo todas las canciones de «{album}». Los archivos no se borran del disco.", &[crate::i18n::Arg::Named("album", &(album))]),
                action: Action::RemoveAlbum(album.to_string()),
            });
        }
        ui.add_space(8.0);

        let indices: Vec<usize> = self
            .st
            .library
            .iter()
            .enumerate()
            .filter(|(_, entry)| album_label(entry) == album)
            .map(|(index, _)| index)
            .collect();
        let rows = self.rows_for(&indices);
        let total: f64 = indices
            .iter()
            .filter_map(|&index| self.st.library.get(index))
            .map(|entry| entry.duration_secs)
            .sum();
        let artist = indices
            .first()
            .and_then(|&index| self.st.library.get(index))
            .map(|entry| entry.artist.clone())
            .unwrap_or_default();
        let cover = self.thumb_of(&indices);
        let seed = self.seed_of(&indices);
        let enabled = !rows.is_empty();
        self.hero(
            ui,
            crate::i18n::tr("ÁLBUM"),
            album,
            &crate::i18n::trf("{artist} · {} · {}", &[crate::i18n::Arg::Pos(&(plural(rows.len(), crate::i18n::tr("pista"), crate::i18n::tr("pistas")))), crate::i18n::Arg::Pos(&(fmt_time(total))), crate::i18n::Arg::Named("artist", &(artist))]),
            cover,
            seed,
            || Action::PlayCollection(indices.clone()),
            enabled,
            actions,
        );

        if rows.is_empty() {
            let text = if self.filter.trim().is_empty() {
                crate::i18n::tr("Este álbum no tiene pistas disponibles.")
            } else {
                crate::i18n::tr("Ninguna pista coincide con la búsqueda.")
            };
            ui.label(
                RichText::new(text)
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }
        self.track_list(ui, &rows, actions);
    }

    fn ui_artist_detail(&mut self, ui: &mut egui::Ui, artist: &str, actions: &mut Vec<Action>) {
        if appearance_chip(
            ui,
            crate::i18n::tr("‹ Volver a artistas"),
            false,
            self.theme.text,
            &self.theme,
        )
        .clicked()
        {
            actions.push(Action::SetView(View::Artists));
        }
        ui.add_space(8.0);

        let indices: Vec<usize> = self
            .st
            .library
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                let value = entry.artist.trim();
                if value.is_empty() {
                    artist == crate::i18n::tr("Desconocido")
                } else {
                    value == artist
                }
            })
            .map(|(index, _)| index)
            .collect();
        let rows = self.rows_for(&indices);
        let total: f64 = indices
            .iter()
            .filter_map(|&index| self.st.library.get(index))
            .map(|entry| entry.duration_secs)
            .sum();
        let albums = {
            let mut names: Vec<String> = indices
                .iter()
                .filter_map(|&index| self.st.library.get(index))
                .map(album_label)
                .collect();
            names.sort();
            names.dedup();
            names.len()
        };
        let cover = self.thumb_of(&indices);
        let seed = self.seed_of(&indices);
        let enabled = !rows.is_empty();
        self.hero(
            ui,
            crate::i18n::tr("ARTISTA"),
            artist,
            &crate::i18n::trf("{} · {albums} álbumes · {}", &[crate::i18n::Arg::Pos(&(plural(rows.len(), crate::i18n::tr("canción"), crate::i18n::tr("canciones")))), crate::i18n::Arg::Pos(&(fmt_time(total))), crate::i18n::Arg::Named("albums", &(albums))]),
            cover,
            seed,
            || Action::PlayCollection(indices.clone()),
            enabled,
            actions,
        );

        if rows.is_empty() {
            let text = if self.filter.trim().is_empty() {
                crate::i18n::tr("Este artista no tiene pistas disponibles.")
            } else {
                crate::i18n::tr("Ninguna pista coincide con la búsqueda.")
            };
            ui.label(
                RichText::new(text)
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }
        self.track_list(ui, &rows, actions);
    }

    // -- Ventana de audio ----------------------------------------------------

    fn ui_audio_window(&mut self, ctx: &egui::Context) {
        if !self.eq_window {
            return;
        }
        let mut open = true;
        let mut settings = *self.eq.lock().unwrap_or_else(|error| error.into_inner());
        let mut gains = settings.gains;
        let mut crossfade = self.crossfade_secs;
        let mut normalize = self
            .norm
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .enabled;
        let mut presets = self.eq_presets.clone();
        let mut presets_changed = false;
        let mut changed = false;

        egui::Window::new(crate::i18n::tr("Audio"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(470.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(crate::i18n::tr("ECUALIZADOR"))
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
                if ui.checkbox(&mut settings.enabled, crate::i18n::tr("Activar ecualizador")).changed() {
                    changed = true;
                }
                ui.add_space(8.0);
                // Rieles de los deslizadores visibles también en temas claros.
                let old_rail = ui.visuals().widgets.inactive.bg_fill;
                ui.visuals_mut().widgets.inactive.bg_fill =
                    self.theme.text_secondary.gamma_multiply(0.5);
                ui.horizontal(|ui| {
                    for (index, label) in EQ_LABELS.iter().enumerate() {
                        ui.vertical(|ui| {
                            if ui
                                .add(
                                    egui::Slider::new(&mut gains[index], -12.0..=12.0)
                                        .vertical()
                                        .show_value(false),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            ui.label(
                                RichText::new(*label)
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                        });
                    }
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::tr("PREAJUSTES"))
                                .size(9.0)
                                .color(self.theme.text_secondary),
                        );
                        for (name, values) in EQ_FIXED_PRESETS {
                            if appearance_chip(ui, crate::i18n::tr(name), false, self.theme.accent, &self.theme)
                                .clicked()
                            {
                                gains = values;
                                changed = true;
                            }
                        }
                        if !presets.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(crate::i18n::tr("PROPIOS"))
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                            let mut remove = None;
                            for (index, preset) in presets.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    if appearance_chip(
                                        ui,
                                        &preset.name,
                                        false,
                                        self.theme.accent,
                                        &self.theme,
                                    )
                                    .clicked()
                                    {
                                        gains = preset.gains;
                                        changed = true;
                                    }
                                    if danger_chip(ui, "✕")
                                        .on_hover_text(crate::i18n::tr("Borrar preajuste"))
                                        .clicked()
                                    {
                                        remove = Some(index);
                                    }
                                });
                            }
                            if let Some(index) = remove {
                                remove_eq_preset(&mut presets, index);
                                presets_changed = true;
                            }
                        }
                    });
                });
                ui.visuals_mut().widgets.inactive.bg_fill = old_rail;

                // Guardar preajuste: fila propia a todo el ancho, con el campo
                // y el botón sin apretarse contra el borde.
                ui.add_space(8.0);
                let field_width = (ui.available_width() - 178.0).max(140.0);
                ui.horizontal(|ui| {
                    egui::Frame::new()
                        .fill(self.theme.card_background)
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            self.theme.text.gamma_multiply(0.20),
                        ))
                        .corner_radius(egui::CornerRadius::same(9))
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.eq_preset_input)
                                    .hint_text(crate::i18n::tr("Nombre del preajuste…"))
                                    .desired_width(field_width)
                                    .frame(false),
                            );
                        });
                    if appearance_chip(
                        ui,
                        crate::i18n::tr("Guardar preajuste"),
                        false,
                        self.theme.accent,
                        &self.theme,
                    )
                    .clicked()
                    {
                        if upsert_eq_preset(&mut presets, &self.eq_preset_input, gains) {
                            self.eq_preset_input.clear();
                            presets_changed = true;
                        } else {
                            self.status =
                                Some(String::from(crate::i18n::tr("Escribe un nombre para el preajuste.")));
                        }
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(2.0);
                ui.label(
                    RichText::new(crate::i18n::tr("FUNDIDO CRUZADO"))
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
                if ui
                    .add(
                        egui::Slider::new(&mut crossfade, 0.0..=12.0)
                            .max_decimals(0)
                            .suffix(" s")
                            .text(crate::i18n::tr("Entre pistas")),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(
                    RichText::new(if crossfade < 0.5 {
                        String::from(crate::i18n::tr("Desactivado"))
                    } else {
                        crate::i18n::trf(
                            "Se mezclan {} s al final de cada pista.",
                            &[crate::i18n::Arg::Pos(&format!("{:.0}", crossfade))],
                        )
                    })
                    .size(9.5)
                    .color(self.theme.text_secondary),
                );
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(2.0);
                ui.label(
                    RichText::new(crate::i18n::tr("NORMALIZACIÓN DE VOLUMEN"))
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
                if ui
                    .checkbox(&mut normalize, crate::i18n::tr("Igualar el volumen entre pistas"))
                    .changed()
                {
                    changed = true;
                }
                ui.label(
                    RichText::new(crate::i18n::tr("Usa la etiqueta ReplayGain de cada archivo. Las pistas sin etiqueta suenan igual que antes."))
                        .size(9.5)
                        .color(self.theme.text_secondary),
                );
            });

        if changed || presets_changed {
            settings.gains = gains;
            *self.eq.lock().unwrap_or_else(|error| error.into_inner()) = settings;
            self.crossfade_secs = crossfade;
            self.norm
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .enabled = normalize;
            self.st.refresh_gain();
            self.eq_presets = presets;
            save_audio_settings(&settings, crossfade, normalize, &self.eq_presets);
        }
        self.eq_window = open;
    }

    /// Ventana de apariencia: tema base, color de acento y densidad.
    fn ui_appearance_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if !self.appearance_window {
            return;
        }
        let mut open = true;
        egui::Window::new(crate::i18n::tr("Apariencia"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .vscroll(true)
            .max_height(660.0)
            .default_width(346.0)
            .show(ctx, |ui| {
                self.ui_appearance_controls(ui, actions);

                ui.add_space(12.0);
                appearance_label(ui, crate::i18n::tr("FOTO DE FONDO"), &self.theme);
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 92.0).max(100.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.bg_input)
                            .hint_text(crate::i18n::tr("Imagen, GIF o vídeo corto…"))
                            .desired_width(width),
                    );
                    if appearance_chip(ui, crate::i18n::tr("Aplicar"), false, self.theme.accent, &self.theme)
                        .clicked()
                    {
                        actions.push(Action::SetBackground(Some(self.bg_input.clone())));
                    }
                });
                if self.settings.background.is_some() {
                    let mut opacity = self.settings.background_opacity * 100.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut opacity, 5.0..=100.0)
                                .max_decimals(0)
                                .suffix(" %")
                                .text(crate::i18n::tr("Visibilidad")),
                        )
                        .changed()
                    {
                        actions.push(Action::SetBackgroundOpacity(opacity / 100.0));
                    }
                    let mut use_colors = self.settings.image_theme;
                    if ui
                        .checkbox(
                            &mut use_colors,
                            RichText::new(crate::i18n::tr("Usar los colores de la foto en el tema"))
                                .size(10.0)
                                .color(self.theme.text_secondary),
                        )
                        .changed()
                    {
                        actions.push(Action::SetImageTheme(use_colors));
                    }
                    if self.settings.image_theme {
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(34.0, 16.0), Sense::hover());
                            let painter = ui.painter();
                            painter.circle_filled(
                                egui::pos2(rect.left() + 7.0, rect.center().y),
                                6.0,
                                self.theme.accent,
                            );
                            painter.circle_filled(
                                egui::pos2(rect.left() + 22.0, rect.center().y),
                                6.0,
                                self.theme.accent_secondary,
                            );
                            ui.label(
                                RichText::new(crate::i18n::tr("Acento y fondos sacados de la foto"))
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                        });
                    }
                    if appearance_chip(ui, crate::i18n::tr("Quitar fondo"), false, self.theme.accent, &self.theme)
                        .clicked()
                    {
                        actions.push(Action::SetBackground(None));
                    }
                } else {
                    ui.label(
                        RichText::new(
                            crate::i18n::tr("Ruta de una imagen, GIF o vídeo de hasta 10 s. El fondo cubre el panel sin deformarse."),
                        )
                        .size(9.0)
                        .color(self.theme.text_secondary),
                    );
                }

                ui.add_space(12.0);
                appearance_label(ui, crate::i18n::tr("TEMAS GUARDADOS"), &self.theme);
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 122.0).max(100.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.theme_name_input)
                            .hint_text(crate::i18n::tr("Nombre del tema…"))
                            .desired_width(width),
                    );
                    if appearance_chip(ui, crate::i18n::tr("Guardar actual"), false, self.theme.accent, &self.theme)
                        .clicked()
                    {
                        actions.push(Action::SaveTheme(self.theme_name_input.clone()));
                    }
                });
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 92.0).max(100.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.theme_import_input)
                            .hint_text(crate::i18n::tr("Ruta de imagen para importar…"))
                            .desired_width(width),
                    );
                    if appearance_chip(ui, crate::i18n::tr("Importar"), false, self.theme.accent, &self.theme)
                        .clicked()
                    {
                        actions.push(Action::ImportTheme {
                            name: self.theme_name_input.clone(),
                            path: self.theme_import_input.clone(),
                        });
                    }
                });
                ui.label(
                    RichText::new(
                        crate::i18n::tr("Guarda la apariencia actual o importa una imagen: se extraen sus colores y queda como tema seleccionable."),
                    )
                    .size(9.0)
                    .color(self.theme.text_secondary),
                );
                if self.saved_themes.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr("Aún no hay temas guardados."))
                            .size(9.5)
                            .color(self.theme.text_secondary),
                    );
                } else {
                    for (index, saved) in self.saved_themes.clone().iter().enumerate() {
                        ui.horizontal(|ui| {
                            let swatch = if saved.image_theme {
                                saved
                                    .background
                                    .as_deref()
                                    .and_then(image_palette)
                                    .and_then(|palette| palette.accent)
                                    .map(|(hue, saturation)| {
                                        hsv_color(hue, saturation.max(0.55), 0.75)
                                    })
                                    .unwrap_or(self.theme.accent)
                            } else {
                                ACCENTS
                                    .get(saved.accent)
                                    .map(|accent| {
                                        Color32::from_rgb(
                                            accent.accent.0,
                                            accent.accent.1,
                                            accent.accent.2,
                                        )
                                    })
                                    .unwrap_or(self.theme.accent)
                            };
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                            ui.painter().circle_filled(rect.center(), 6.0, swatch);
                            ui.label(
                                RichText::new(&saved.name).size(10.0).color(self.theme.text),
                            );
                            if appearance_chip(ui, crate::i18n::tr("Aplicar"), false, self.theme.accent, &self.theme)
                                .clicked()
                            {
                                actions.push(Action::ApplyTheme(index));
                            }
                            if appearance_chip(ui, crate::i18n::tr("Borrar"), false, self.theme.accent, &self.theme)
                                .clicked()
                            {
                                actions.push(Action::DeleteTheme(index));
                            }
                        });
                    }
                }

                ui.add_space(12.0);
                appearance_label(ui, "DISCORD", &self.theme);
                let (text, color) = match &self.presence_status {
                    PresenceStatus::Disabled => (
                        String::from(
                            crate::i18n::tr("Sin client id: crea ~/.config/music-player/discord_client_id con el id de tu aplicación."),
                        ),
                        self.theme.text_secondary,
                    ),
                    PresenceStatus::Connecting => (
                        String::from(crate::i18n::tr("Conectando con Discord…")),
                        self.theme.text_secondary,
                    ),
                    PresenceStatus::Connected => (
                        String::from(crate::i18n::tr("Conectado: la canción se muestra en tu perfil.")),
                        self.theme.accent,
                    ),
                    PresenceStatus::Error(err) => (
                        crate::i18n::trf("Sin conexión: {err}", &[crate::i18n::Arg::Named("err", &(err))]),
                        Color32::from_rgb(236, 128, 128),
                    ),
                };
                ui.label(RichText::new(text).size(9.5).color(color));

                ui.add_space(10.0);
                ui.label(
                    RichText::new(crate::i18n::tr("Los cambios se aplican al instante y se guardan solos."))
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
            });
        self.appearance_window = open;
    }

    /// Ventana con la lista de atajos de teclado.
    fn ui_shortcuts_window(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_window {
            return;
        }
        let mut open = true;
        egui::Window::new(crate::i18n::tr("Atajos de teclado"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(392.0)
            .show(ctx, |ui| {
                for (title, rows) in [
                    (
                        crate::i18n::tr("REPRODUCCIÓN"),
                        &[
                            (crate::i18n::tr("Espacio"), crate::i18n::tr("Reproducir o pausar")),
                            (crate::i18n::tr("Ctrl + ← / →"), crate::i18n::tr("Pista anterior o siguiente")),
                            ("← / →", crate::i18n::tr("Retroceder o avanzar 5 s")),
                            (crate::i18n::tr("Mayús + ← / →"), crate::i18n::tr("Retroceder o avanzar 30 s")),
                            (crate::i18n::tr("Ctrl + ↑ / ↓"), crate::i18n::tr("Subir o bajar el volumen")),
                            (crate::i18n::tr("Teclas multimedia"), crate::i18n::tr("Funcionan aunque la ventana no tenga foco")),
                        ][..],
                    ),
                    (
                        crate::i18n::tr("NAVEGACIÓN"),
                        &[
                            (crate::i18n::tr("Ctrl + F"), crate::i18n::tr("Ir al buscador")),
                            ("1 … 6", crate::i18n::tr("Inicio, Biblioteca, Álbumes, Artistas, Cola e Historial")),
                            ("S", crate::i18n::tr("Activar o desactivar el aleatorio")),
                            ("R", crate::i18n::tr("Cambiar el modo de repetición")),
                            ("T", crate::i18n::tr("Alternar tema claro y oscuro")),
                            ("F1", crate::i18n::tr("Mostrar u ocultar esta ventana")),
                            ("F11", crate::i18n::tr("Alternar pantalla completa")),
                            (crate::i18n::tr("Esc"), crate::i18n::tr("Salir de pantalla completa, cerrar «Ahora suena» o las ventanas")),
                        ][..],
                    ),
                ] {
                    appearance_label(ui, title, &self.theme);
                    for (keys, action) in rows {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [124.0, 16.0],
                                egui::Label::new(
                                    RichText::new(*keys)
                                        .monospace()
                                        .size(10.0)
                                        .color(self.theme.accent),
                                ),
                            );
                            ui.label(
                                RichText::new(*action)
                                    .size(10.0)
                                    .color(self.theme.text_secondary),
                            );
                        });
                    }
                    ui.add_space(10.0);
                }
            });
        self.shortcuts_window = open;
    }

    /// Ventana de letras: resalta la línea que suena y la mantiene a la vista.
    fn ui_lyrics_window(&mut self, ctx: &egui::Context) {
        if !self.lyrics_window {
            return;
        }
        let mut open = true;
        let active = if self.lyrics.is_synced() {
            self.lyrics.index_at(self.st.elapsed())
        } else {
            None
        };
        let lines = self.lyrics.lines.clone();
        let plain = self.lyrics.plain.clone();
        let status = self.lyrics_status.clone();
        let loading = self.lyrics_rx.is_some();
        let mut scrolled = self.lyrics_scrolled;
        egui::Window::new(crate::i18n::tr("Letras"))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_width(420.0)
            .default_height(360.0)
            .show(ctx, |ui| {
                if !lines.is_empty() {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (index, line) in lines.iter().enumerate() {
                                let is_active = Some(index) == active;
                                let text = if line.text.trim().is_empty() {
                                    "♪"
                                } else {
                                    line.text.as_str()
                                };
                                let rich = if is_active {
                                    RichText::new(text)
                                        .size(14.0)
                                        .strong()
                                        .color(self.theme.accent)
                                } else {
                                    RichText::new(text)
                                        .size(12.0)
                                        .color(self.theme.text_secondary)
                                };
                                let response = ui.label(rich);
                                if is_active && scrolled != Some(index) {
                                    response.scroll_to_me(Some(egui::Align::Center));
                                    scrolled = Some(index);
                                }
                            }
                        });
                } else if !plain.trim().is_empty() {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label(RichText::new(&plain).size(12.0).color(self.theme.text));
                        });
                } else {
                    ui.horizontal(|ui| {
                        if loading {
                            ui.spinner();
                        }
                        ui.label(
                            RichText::new(
                                status.unwrap_or_else(|| String::from(crate::i18n::tr("Sin letras disponibles."))),
                            )
                            .size(12.0)
                            .color(self.theme.text_secondary),
                        );
                    });
                    if !loading {
                        ui.add_space(6.0);
                        if ui.button(crate::i18n::tr("Buscar en LRCLIB")).clicked() {
                            let path = self.lyrics_for.clone();
                            if let Some(entry) = path.and_then(|path| {
                                self.st
                                    .library
                                    .iter()
                                    .find(|entry| entry.path == path)
                                    .cloned()
                            }) {
                                self.open_lyrics(&entry);
                            }
                        }
                    }
                }
            });
        self.lyrics_scrolled = scrolled;
        if !open {
            self.lyrics_window = false;
        }
    }

    fn ui_tag_editor_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(index) = self.tag_editor else {
            return;
        };
        let mut open = true;
        egui::Window::new(crate::i18n::tr("Editar etiquetas"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(360.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(crate::i18n::tr("Título"))
                        .size(9.5)
                        .color(self.theme.text_secondary),
                );
                ui.text_edit_singleline(&mut self.tag_title);
                ui.label(
                    RichText::new(crate::i18n::tr("Artista"))
                        .size(9.5)
                        .color(self.theme.text_secondary),
                );
                ui.text_edit_singleline(&mut self.tag_artist);
                ui.label(
                    RichText::new(crate::i18n::tr("Álbum"))
                        .size(9.5)
                        .color(self.theme.text_secondary),
                );
                ui.text_edit_singleline(&mut self.tag_album);
                ui.label(
                    RichText::new(crate::i18n::tr("Carátula (ruta a imagen)"))
                        .size(9.5)
                        .color(self.theme.text_secondary),
                );
                ui.text_edit_singleline(&mut self.tag_cover_input);
                if ui.button(crate::i18n::tr("Cargar carátula")).clicked() {
                    if let Ok(bytes) = std::fs::read(self.tag_cover_input.trim()) {
                        self.tag_cover_bytes = Some(bytes);
                        self.status = Some(String::from(crate::i18n::tr("Carátula cargada.")));
                    } else {
                        self.status = Some(String::from(crate::i18n::tr("No se pudo leer la imagen.")));
                    }
                }
                if self.cover_rx.is_none()
                    && ui
                        .button(crate::i18n::tr("Buscar carátula"))
                        .on_hover_text(crate::i18n::tr("Busca en iTunes con el título y el artista de arriba"))
                        .clicked()
                {
                    actions.push(Action::FetchCover(index));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, crate::i18n::tr("Guardar"), &self.theme).clicked() {
                        actions.push(Action::SaveTagEditor);
                    }
                    if ui.button(crate::i18n::tr("Cerrar")).clicked() {
                        actions.push(Action::CloseTagEditor);
                    }
                });
            });
        if !open {
            actions.push(Action::CloseTagEditor);
        }
    }

    fn ui_sleep_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if !self.sleep_window {
            return;
        }
        let mut open = true;
        egui::Window::new(crate::i18n::tr("Temporizador"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(286.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(crate::i18n::tr("Detener la música dentro de…"))
                        .size(10.0)
                        .color(self.theme.text_secondary),
                );
                ui.label(
                    RichText::new(crate::i18n::tr("En los últimos 8 segundos el volumen baja poco a poco."))
                        .size(10.0)
                        .color(self.theme.text_secondary),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for minutes in [5_u32, 10, 15, 30, 45, 60, 90] {
                        let label = if minutes == 60 {
                            String::from(crate::i18n::tr("1 h"))
                        } else {
                            crate::i18n::trf("{minutes} min", &[crate::i18n::Arg::Named("minutes", &(minutes))])
                        };
                        if appearance_chip(ui, &label, false, self.theme.accent, &self.theme)
                            .clicked()
                        {
                            actions.push(Action::SetSleepTimer(Some(minutes)));
                        }
                    }
                });
                ui.add_space(10.0);
                match self.sleep_at {
                    Some(at) => {
                        let left = at.saturating_duration_since(Instant::now());
                        ui.label(
                            RichText::new(crate::i18n::trf("Quedan {}", &[crate::i18n::Arg::Pos(&(fmt_time(left.as_secs_f64())))]))
                                .size(11.0)
                                .color(self.theme.accent),
                        );
                        if appearance_chip(ui, crate::i18n::tr("Desactivar"), true, self.theme.accent, &self.theme)
                            .clicked()
                        {
                            actions.push(Action::SetSleepTimer(None));
                        }
                    }
                    None => {
                        ui.label(
                            RichText::new(crate::i18n::tr("Sin temporizador."))
                                .size(10.0)
                                .color(self.theme.text_secondary),
                        );
                    }
                }
            });
        self.sleep_window = open;
    }

    /// Pinta el fondo elegido detrás del contenido. La imagen cubre todo el
    /// panel recortando el sobrante (sin deformarla); los GIF y vídeos cortos
    /// avanzan fotograma a fotograma.
    fn paint_background(&mut self, ui: &egui::Ui) {
        let rect = ui.clip_rect();
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        let alpha = (self.settings.background_opacity.clamp(0.05, 1.0) * 255.0) as u8;
        let tint = Color32::from_white_alpha(alpha);
        let painter = ui.painter().clone();
        let reduce_motion = self.settings.reduce_motion;

        // Detrás, la copia difuminada rellena lo que deje ver un PNG
        // transparente (en una foto opaca no se pinta).
        if let Some(blur) = self.bg_blur.as_ref() {
            paint_cover(&painter, blur.id(), blur.size_vec2(), rect, tint);
        }
        if let Some(texture) = self.bg_texture.as_ref() {
            paint_cover(&painter, texture.id(), texture.size_vec2(), rect, tint);
        }
        if let Some(gif) = self.bg_gif.as_mut() {
            gif.tick(reduce_motion);
            paint_cover(
                &painter,
                gif.texture.id(),
                gif.texture.size_vec2(),
                rect,
                tint,
            );
            if !reduce_motion {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f32(gif.next_in(reduce_motion)));
            }
        }
        if let Some(video) = self.bg_video.as_mut() {
            let mut latest = None;
            while let Ok(image) = video.frames.try_recv() {
                latest = Some(image);
            }
            if let Some(image) = latest {
                if !reduce_motion {
                    video
                        .texture
                        .set(image, egui::TextureOptions::LINEAR);
                }
            }
            paint_cover(
                &painter,
                video.texture.id(),
                video.texture.size_vec2(),
                rect,
                tint,
            );
            if !reduce_motion {
                ui.ctx()
                    .request_repaint_after(Duration::from_millis(33));
            }
        }

        // Velo suave del color del tema: los textos sueltos se leen sobre
        // cualquier foto o vídeo, también en los temas claros.
        let has_bg = self.bg_blur.is_some()
            || self.bg_texture.is_some()
            || self.bg_gif.is_some()
            || self.bg_video.is_some();
        if has_bg {
            let bg = self.theme.background;
            let veil = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 140);
            painter.rect_filled(rect, 0.0, veil);
        }
    }

    /// Decodifica el fondo sólo cuando cambia la ruta elegida.
    pub(crate) fn ensure_background(&mut self, ctx: &egui::Context) {
        let wanted = self.settings.background.clone();
        if wanted == self.bg_loaded {
            return;
        }
        self.bg_loaded = wanted.clone();
        self.bg_texture = None;
        self.bg_blur = None;
        self.bg_gif = None;
        self.bg_video = None;
        let Some(path) = wanted else { return };
        let file = Path::new(&path);
        if is_gif_path(file) {
            match load_gif(ctx, file) {
                Some(gif) => self.bg_gif = Some(gif),
                None => {
                    self.status = Some(String::from(crate::i18n::tr("No se pudo abrir ese GIF de fondo.")));
                }
            }
        } else if is_video_path(file) {
            match load_video(ctx, file) {
                Ok(video) => self.bg_video = Some(video),
                Err(message) => self.status = Some(message),
            }
        } else {
            match load_background(ctx, &path) {
                Some((front, blur)) => {
                    self.bg_texture = Some(front);
                    self.bg_blur = blur;
                }
                None => {
                    self.status = Some(String::from(crate::i18n::tr("No se pudo abrir la imagen de fondo.")));
                }
            }
        }
    }

    /// Diálogo de confirmación para borrados (playlist y álbum).
    fn ui_confirm_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(pending) = self.confirm.clone() else {
            return;
        };
        let mut open = true;
        let mut confirmed = false;
        let mut cancelled = false;
        egui::Window::new(pending.title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(330.0);
                ui.label(RichText::new(pending.body).size(12.0).color(self.theme.text));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if appearance_chip(ui, crate::i18n::tr("Cancelar"), false, self.theme.accent, &self.theme)
                        .clicked()
                    {
                        cancelled = true;
                    }
                    let confirm_label = if matches!(pending.action, Action::ConfirmImportBackup(_)) {
                        crate::i18n::tr("Sí, importar")
                    } else {
                        crate::i18n::tr("Sí, quitar")
                    };
                    if danger_chip(ui, confirm_label).clicked() {
                        confirmed = true;
                    }
                });
            });
        if confirmed {
            actions.push(pending.action);
            self.confirm = None;
        } else if cancelled || !open {
            self.confirm = None;
        }
    }

    fn row_action(&self, target: RowTarget) -> Action {
        match target {
            RowTarget::Library(index) => Action::PlayLibrary(index),
            RowTarget::Queue(position) => Action::Select(position),
            RowTarget::Playlist(playlist, track) => Action::PlayPlaylistTrack(playlist, track),
            RowTarget::Yt(index) => Action::PlayYt(index),
        }
    }

    fn track_list(&self, ui: &mut egui::Ui, rows: &[TrackRow], actions: &mut Vec<Action>) {
        // Se deja un margen a la derecha para que los botones de la cola queden
        // dentro del área interactiva del ScrollArea.
        let width = (ui.available_width() - 16.0).max(120.0);
        let queue_view = rows.iter().any(|row| row.queue_pos.is_some());
        let show_album = width > 620.0 && !queue_view;
        // Las filas con papelera dejan hueco a la derecha de la duración.
        let removable = rows.iter().any(|row| row.remove.is_some());
        let current_lib = self.st.queue.get(self.st.queue_position).copied();

        // Barra de la selección múltiple (solo en listas de la biblioteca).
        let library_rows = rows
            .iter()
            .any(|row| matches!(row.target, RowTarget::Library(_)));
        if library_rows && !self.selection.is_empty() {
            egui::Frame::new()
                .fill(self.theme.accent.gamma_multiply(0.10))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::trf("{} seleccionadas", &[crate::i18n::Arg::Pos(&(self.selection.len()))]))
                                .size(11.0)
                                .color(self.theme.text),
                        );
                        ui.add_space(4.0);
                        if appearance_chip(
                            ui,
                            crate::i18n::tr("Reproducir"),
                            false,
                            self.theme.accent,
                            &self.theme,
                        )
                        .clicked()
                        {
                            actions.push(Action::PlaySelected);
                        }
                        if appearance_chip(
                            ui,
                            crate::i18n::tr("Añadir a playlist"),
                            false,
                            self.theme.accent,
                            &self.theme,
                        )
                        .clicked()
                        {
                            actions.push(Action::AddSelectedToPlaylist);
                        }
                        if danger_chip(ui, crate::i18n::tr("Quitar de la biblioteca")).clicked() {
                            actions.push(Action::RemoveSelected);
                        }
                        if appearance_chip(
                            ui,
                            crate::i18n::tr("Quitar selección"),
                            false,
                            self.theme.accent,
                            &self.theme,
                        )
                        .clicked()
                        {
                            actions.push(Action::ClearSelection);
                        }
                    });
                });
            ui.add_space(6.0);
        }

        // Cabecera de columnas.
        let (header, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
        {
            let painter = ui.painter();
            let color = self.theme.text_secondary;
            let font = FontId::proportional(8.5);
            painter.text(
                egui::pos2(header.left() + 20.0, header.center().y),
                Align2::CENTER_CENTER,
                "#",
                font.clone(),
                color,
            );
            painter.text(
                egui::pos2(header.left() + 92.0, header.center().y),
                Align2::LEFT_CENTER,
                crate::i18n::tr("TÍTULO"),
                font.clone(),
                color,
            );
            if show_album {
                painter.text(
                    egui::pos2(header.right() - 320.0, header.center().y),
                    Align2::LEFT_CENTER,
                    crate::i18n::tr("ÁLBUM"),
                    font.clone(),
                    color,
                );
            }
            painter.text(
                egui::pos2(
                    if queue_view {
                        header.right() - 108.0
                    } else if removable {
                        header.right() - 70.0
                    } else {
                        header.right() - 40.0
                    },
                    header.center().y,
                ),
                Align2::RIGHT_CENTER,
                crate::i18n::tr("DURACIÓN"),
                font,
                color,
            );
        }

        for (index, row) in rows.iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(width, self.theme.row_height),
                Sense::click_and_drag(),
            );
            let response = response.a11y(format!(
                "{} — {} · {}",
                row.title,
                row.artist,
                fmt_time(row.secs)
            ));
            focus_ring(ui, rect, &response, self.theme.accent, 10.0);
            let hover = ui
                .ctx()
                .animate_bool_with_time(response.id, response.hovered(), motion(ui, 0.10));
            let is_current = row.lib_idx.is_some() && row.lib_idx == current_lib;
            let selected = matches!(row.target, RowTarget::Library(index) if self.selection.contains(&index));

            if ui.is_rect_visible(rect) {
                let painter = ui.painter();
                if is_current {
                    painter.rect_filled(rect, 10.0, self.theme.accent.gamma_multiply(0.15));
                } else if selected {
                    painter.rect_filled(rect, 10.0, self.theme.accent.gamma_multiply(0.12));
                } else if hover > 0.01 {
                    painter.rect_filled(
                        rect,
                        10.0,
                        self.theme.card_background.gamma_multiply(0.7 * hover),
                    );
                }

                if is_current && self.st.playing {
                    mini_equalizer(
                        painter,
                        Rect::from_center_size(
                            egui::pos2(rect.left() + 20.0, rect.center().y),
                            Vec2::new(12.0, 12.0),
                        ),
                        self.theme.accent,
                        ui.input(|i| i.time) as f32,
                    );
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
                } else if selected {
                    // Marca de seleccionada: un check en el hueco del número.
                    let center = egui::pos2(rect.left() + 20.0, rect.center().y);
                    painter.circle_filled(center, 7.5, self.theme.accent);
                    let tick = egui::Stroke::new(1.6_f32, self.theme.background);
                    painter.line_segment(
                        [center + Vec2::new(-3.6, 0.0), center + Vec2::new(-0.8, 2.8)],
                        tick,
                    );
                    painter.line_segment(
                        [center + Vec2::new(-0.8, 2.8), center + Vec2::new(3.8, -2.6)],
                        tick,
                    );
                } else {
                    painter.text(
                        egui::pos2(rect.left() + 20.0, rect.center().y),
                        Align2::CENTER_CENTER,
                        format!("{}", index + 1),
                        FontId::proportional(10.0),
                        self.theme.text_secondary,
                    );
                }

                let cover_rect = Rect::from_center_size(
                    egui::pos2(rect.left() + 62.0, rect.center().y),
                    Vec2::splat(38.0),
                );
                draw_cover(painter, cover_rect, row.thumb, row.seed, 10.0, &self.theme);

                let title_color = if is_current {
                    self.theme.accent
                } else {
                    self.theme.text
                };
                let clip_right = if show_album {
                    rect.right() - 328.0
                } else if queue_view {
                    rect.right() - 94.0
                } else if row.remove.is_some() {
                    rect.right() - 80.0
                } else {
                    rect.right() - 50.0
                };
                let text_painter = painter.with_clip_rect(Rect::from_min_max(
                    egui::pos2(rect.left() + 92.0, rect.top()),
                    egui::pos2(clip_right, rect.bottom()),
                ));
                text_painter.text(
                    egui::pos2(rect.left() + 92.0, rect.center().y - 8.0),
                    Align2::LEFT_CENTER,
                    &row.title,
                    FontId::proportional(12.5),
                    title_color,
                );
                text_painter.text(
                    egui::pos2(rect.left() + 92.0, rect.center().y + 8.0),
                    Align2::LEFT_CENTER,
                    &row.artist,
                    FontId::proportional(10.0),
                    self.theme.text_secondary,
                );

                if show_album {
                    // La columna del álbum termina antes de la duración: antes se
                    // solapaban cuando el nombre era largo (p. ej. «CHROMAKOPIA»).
                    let album_right = rect.right() - 102.0;
                    painter
                        .with_clip_rect(Rect::from_min_max(
                            egui::pos2(rect.right() - 320.0, rect.top()),
                            egui::pos2(album_right, rect.bottom()),
                        ))
                        .text(
                            egui::pos2(rect.right() - 320.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            &row.album,
                            FontId::proportional(10.5),
                            self.theme.text_secondary,
                        );
                }

                painter.text(
                    egui::pos2(
                        if row.queue_pos.is_some() {
                            rect.right() - 108.0
                        } else if row.remove.is_some() {
                            rect.right() - 70.0
                        } else {
                            rect.right() - 40.0
                        },
                        rect.center().y,
                    ),
                    Align2::RIGHT_CENTER,
                    fmt_time(row.secs),
                    FontId::proportional(10.0),
                    self.theme.text_secondary,
                );

                // En la cola no se dibuja el botón «+»: manda el de quitar.
                let mut handled = row.queue_pos.is_some();
                let mut queue_clicked = None;
                if let Some(position) = row.queue_pos {
                    let pointer = ui.input(|i| i.pointer.hover_pos()).unwrap_or_default();
                    for (offset, icon) in [
                        (78.0_f32, Icon::Next),
                        (56.0, Icon::ArrowUp),
                        (34.0, Icon::ArrowDown),
                        (12.0, Icon::Trash),
                    ] {
                        let control = Rect::from_center_size(
                            egui::pos2(rect.right() - offset, rect.center().y),
                            Vec2::splat(18.0),
                        );
                        let control_hover = control.contains(pointer);
                        if control_hover {
                            painter.circle_filled(
                                control.center(),
                                8.5,
                                self.theme.accent.gamma_multiply(0.22),
                            );
                        }
                        paint_icon(
                            painter,
                            control.shrink(4.5),
                            icon,
                            if control_hover {
                                self.theme.accent
                            } else {
                                self.theme.text_secondary
                            },
                        );
                    }
                    // Arrastrar y soltar: se marca la fila de origen y, al
                    // soltar sobre otra, se mueve a esa posición.
                    if response.drag_started() {
                        actions.push(Action::QueueDragStart(position));
                    }
                    if let Some(from) = self.queue_drag {
                        if from != position {
                            let pointer = ui
                                .input(|i| i.pointer.interact_pos())
                                .unwrap_or_default();
                            if rect.contains(pointer) {
                                painter.line_segment(
                                    [
                                        egui::pos2(rect.left() + 8.0, rect.top() + 1.0),
                                        egui::pos2(rect.right() - 8.0, rect.top() + 1.0),
                                    ],
                                    egui::Stroke::new(2.0_f32, self.theme.accent),
                                );
                                if ui.input(|i| i.pointer.any_released()) {
                                    actions.push(Action::QueueDragEnd(position));
                                }
                            }
                        }
                    }
                    // El clic se toma de la fila y se reparte por zonas: los
                    // botones quedan pegados al borde y el ScrollArea recorta
                    // widgets interactivos tan a la derecha.
                    if response.clicked() {
                        if let Some(point) = response.interact_pointer_pos() {
                            let edge = rect.right();
                            queue_clicked = if point.x > edge - 24.0 {
                                Some(Action::QueueRemove(position))
                            } else if point.x > edge - 46.0 {
                                Some(Action::QueueMoveDown(position))
                            } else if point.x > edge - 68.0 {
                                Some(Action::QueueMoveUp(position))
                            } else if point.x > edge - 90.0 {
                                Some(Action::QueuePlayNext(position))
                            } else {
                                None
                            };
                        }
                    }
                    if let Some(action) = queue_clicked {
                        handled = true;
                        actions.push(action);
                    } else if response
                        .clone()
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        handled = true;
                        actions.push(self.row_action(row.target));
                    }
                }

                if !handled {
                    // Papelera de la fila: quita de la biblioteca o de la playlist.
                    if let Some(remove) = &row.remove {
                        let trash_rect = Rect::from_center_size(
                            egui::pos2(rect.right() - 42.0, rect.center().y),
                            Vec2::splat(20.0),
                        );
                        let trash_hover = ui.ctx().animate_bool_with_time(
                            response.id.with("remove"),
                            trash_rect.contains(
                                ui.input(|i| i.pointer.hover_pos()).unwrap_or_default(),
                            ),
                            motion(ui, 0.10),
                        );
                        if trash_hover > 0.05 {
                            painter.circle_filled(
                                trash_rect.center(),
                                9.0,
                                self.theme.accent.gamma_multiply(0.25 * trash_hover),
                            );
                        }
                        paint_icon(
                            painter,
                            trash_rect.shrink(4.5),
                            Icon::Trash,
                            self.theme
                                .text_secondary
                                .gamma_multiply(0.70 + 0.30 * trash_hover),
                        );
                        let trash_response = ui.interact(
                            trash_rect,
                            response.id.with("remove-click"),
                            Sense::click(),
                        );
                        let (tooltip, menu_label) = match remove {
                            Action::RemovePlaylistTrack(..) => {
                                (crate::i18n::tr("Quitar de la playlist"), crate::i18n::tr("Quitar de la playlist"))
                            }
                            _ => (
                                crate::i18n::tr("Quitar de la biblioteca (el archivo no se borra)"),
                                crate::i18n::tr("Quitar de la biblioteca"),
                            ),
                        };
                        let trash_response = trash_response.a11y(tooltip);
                        if trash_response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tooltip)
                            .clicked()
                        {
                            handled = true;
                            actions.push(remove.clone());
                        }
                        // Misma acción con el botón derecho, más fácil de encontrar.
                        response.context_menu(|ui| {
                            if let Some(lib) = row.lib_idx {
                                if ui.button(crate::i18n::tr("Reproducir a continuación")).clicked() {
                                    actions.push(Action::PlayNext(lib));
                                    ui.close();
                                }
                                if ui.button(crate::i18n::tr("Añadir al final de la cola")).clicked() {
                                    actions.push(Action::AddToQueue(lib));
                                    ui.close();
                                }
                                ui.separator();
                            }
                            if let RowTarget::Library(index) = row.target {
                                let is_fav = self.favorites.contains(
                                    &self.st.library[index].path,
                                );
                                let label = if is_fav {
                                    crate::i18n::tr("Quitar de favoritos")
                                } else {
                                    crate::i18n::tr("Marcar como favorito")
                                };
                                if ui.button(label).clicked() {
                                    actions.push(Action::ToggleFavorite(index));
                                    ui.close();
                                }
                                if ui.button(crate::i18n::tr("Ver letras")).clicked() {
                                    actions.push(Action::ViewLyrics(index));
                                    ui.close();
                                }
                                if ui.button(crate::i18n::tr("Editar etiquetas")).clicked() {
                                    actions.push(Action::OpenTagEditor(index));
                                    ui.close();
                                }
                            }
                            if ui.button(menu_label).clicked() {
                                actions.push(remove.clone());
                                ui.close();
                            }
                        });
                    }
                }

                if !handled {
                    let plus_rect = Rect::from_center_size(
                        egui::pos2(rect.right() - 12.0, rect.center().y),
                        Vec2::splat(18.0),
                    );
                    let plus_hover = ui.ctx().animate_bool_with_time(
                        response.id.with("add"),
                        plus_rect.contains(
                            ui.input(|i| i.pointer.hover_pos()).unwrap_or_default(),
                        ),
                        motion(ui, 0.10),
                    );
                    if plus_hover > 0.05 {
                        painter.circle_filled(
                            plus_rect.center(),
                            9.0,
                            self.theme.accent.gamma_multiply(0.25 * plus_hover),
                        );
                    }
                    paint_icon(
                        painter,
                        plus_rect.shrink(4.0),
                        Icon::Plus,
                        self.theme
                            .text_secondary
                            .gamma_multiply(0.55 + 0.45 * plus_hover),
                    );

                    let plus_response =
                        ui.interact(plus_rect, response.id.with("add-click"), Sense::click())
                            .a11y(crate::i18n::tr("Añadir a la playlist"));
                    if plus_response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        match row.lib_idx {
                            Some(lib) => actions.push(Action::AddToPlaylist(lib)),
                            None => actions.push(self.row_action(row.target)),
                        }
                    } else if response.clicked() {
                        let (command, shift) = ui
                            .input(|i| (i.modifiers.command, i.modifiers.shift));
                        if let RowTarget::Library(lib) = row.target {
                            if command {
                                actions.push(Action::ToggleSelect(lib));
                            } else if shift {
                                let from = self.selection_anchor.and_then(|anchor| {
                                    rows.iter()
                                        .position(|r| r.target == RowTarget::Library(anchor))
                                });
                                let to = rows.iter().position(|r| r.target == row.target);
                                match (from, to) {
                                    (Some(from), Some(to)) => {
                                        let (low, high) =
                                            if from <= to { (from, to) } else { (to, from) };
                                        let range: Vec<usize> = rows[low..=high]
                                            .iter()
                                            .filter_map(|r| match r.target {
                                                RowTarget::Library(index) => Some(index),
                                                _ => None,
                                            })
                                            .collect();
                                        actions.push(Action::SelectRange(range));
                                    }
                                    _ => actions.push(Action::ToggleSelect(lib)),
                                }
                            } else {
                                actions.push(Action::ClearSelection);
                                actions.push(Action::PlayLibrary(lib));
                            }
                        } else {
                            actions.push(self.row_action(row.target));
                        }
                    }
                }
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        }
    }
}
