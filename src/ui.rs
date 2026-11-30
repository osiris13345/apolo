//! Interfaz tipo dashboard: barra superior con buscador, panel lateral de
//! navegación y playlists, cabecera con portada grande, lista de pistas y barra
//! de reproducción inferior.

use super::{
    fmt_time, paint_icon, save_audio_settings, Action, App, CustomTheme, Density, Icon, ThemeKind,
    View, ACCENTS, EQ_LABELS,
};
use egui::{Align, Align2, Color32, FontId, Rect, RichText, Sense, Vec2};
use std::path::Path;

/// Botón compacto de selección de la ventana de apariencia.
fn appearance_chip(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    accent: Color32,
    theme: &CustomTheme,
) -> egui::Response {
    let text_color = if selected { Color32::WHITE } else { theme.text };
    ui.add(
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
    )
}

/// Qué hacer al pulsar una fila de la lista.
#[derive(Clone, Copy)]
enum RowTarget {
    Library(usize),
    Queue(usize),
    Playlist(usize, usize),
    Yt(usize),
}

/// Una fila de la lista de pistas, ya preparada para dibujar.
struct TrackRow {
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
}

/// Nombre del grupo para las pistas sin álbum.
const SIN_ALBUM: &str = "Sin álbum";

/// Álbum visible de una pista (o el marcador de «sin álbum»).
fn album_label(entry: &super::LibraryEntry) -> String {
    let value = entry.album.trim();
    if value.is_empty() {
        String::from(SIN_ALBUM)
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

/// Color pastel estable para las portadas sin imagen.
fn cover_color(seed: u64) -> Color32 {
    let hue = (seed % 360) as f32 / 360.0;
    Color32::from(egui::ecolor::Hsva::new(hue, 0.38, 0.86, 1.0))
}

fn draw_cover(
    painter: &egui::Painter,
    rect: Rect,
    thumb: Option<egui::TextureId>,
    seed: u64,
    radius: f32,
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
            painter.rect_filled(rect, radius, cover_color(seed));
            let icon_rect =
                Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.38));
            paint_icon(
                painter,
                icon_rect,
                Icon::MusicNote,
                Color32::from_rgba_unmultiplied(255, 255, 255, 190),
            );
        }
    }
}

/// Fila de navegación del panel lateral.
fn nav_row(ui: &mut egui::Ui, icon: Icon, label: &str, active: bool, theme: &CustomTheme) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);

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
fn seek_bar(ui: &mut egui::Ui, fraction: f32, width: f32, theme: &CustomTheme) -> Option<f32> {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 4.0));
    let hover = ui.ctx().animate_bool_with_time(
        response.id,
        response.hovered() || response.dragged(),
        0.12,
    );

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(track, 2.0, theme.text_secondary.gamma_multiply(0.28));
        let filled = track.width() * fraction.clamp(0.0, 1.0);
        if filled > 0.5 {
            painter.rect_filled(
                Rect::from_min_size(track.min, Vec2::new(filled, track.height())),
                2.0,
                theme.accent,
            );
        }
        painter.circle_filled(
            egui::pos2(track.left() + filled, track.center().y),
            4.0 + 2.5 * hover,
            theme.text,
        );
    }

    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() || response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            return Some(((pos.x - track.left()) / track.width()).clamp(0.0, 1.0));
        }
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
        self.ui_top_bar(ctx, &mut actions);
        // La barra de reproducción va antes que el panel lateral para ocupar
        // todo el ancho de la ventana, como en el diseño de referencia.
        self.ui_player_bar(ctx, &mut actions);
        self.ui_sidebar(ctx, &mut actions);
        self.ui_content(ctx, &mut actions);
        self.ui_audio_window(ctx);
        self.ui_appearance_window(ctx, &mut actions);
        actions
    }

    /// Decodifica una vez las carátulas de la biblioteca para la lista.
    fn ensure_thumbs(&mut self, ctx: &egui::Context) {
        let pending: Vec<(std::path::PathBuf, Vec<u8>)> = self
            .st
            .library
            .iter()
            .filter(|entry| entry.cover.is_some() && !self.thumbs.contains_key(&entry.path))
            .map(|entry| (entry.path.clone(), entry.cover.clone().unwrap_or_default()))
            .collect();

        for (path, bytes) in pending {
            let texture = image::load_from_memory(&bytes).ok().and_then(|image| {
                let thumb = image.resize_to_fill(64, 64, image::imageops::FilterType::Triangle);
                let rgba = thumb.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                if size[0] == 0 || size[1] == 0 {
                    return None;
                }
                Some(ctx.load_texture(
                    format!("thumb:{}", path.display()),
                    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                    egui::TextureOptions::LINEAR,
                ))
            });
            self.thumbs.insert(path, texture);
        }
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
                            RichText::new("music player")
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
                                            .hint_text("Buscar en tu música…")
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
                            .on_hover_text(if light { "Tema oscuro" } else { "Tema claro" })
                            .clicked()
                        {
                            actions.push(Action::ToggleTheme);
                        }
                        ui.add_space(6.0);
                        if super::icon_button(
                            ui,
                            Icon::Palette,
                            20.0,
                            if self.appearance_window {
                                self.theme.accent
                            } else {
                                self.theme.text_secondary
                            },
                            self.appearance_window,
                        )
                        .on_hover_text("Apariencia")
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
                        // Marca.
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                            gradient_block(
                                ui.painter(),
                                rect,
                                self.theme.accent,
                                self.theme.accent_secondary,
                                9.0,
                            );
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(rect.center(), Vec2::splat(15.0)),
                                Icon::MusicNote,
                                Color32::WHITE,
                            );
                            ui.add_space(2.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new("APOLO").size(13.5).strong());
                                ui.label(
                                    RichText::new("Music Player")
                                        .size(9.0)
                                        .color(self.theme.text_secondary),
                                );
                            });
                        });

                        ui.add_space(16.0);

                        let views = [
                            (View::Library, Icon::Library, "Biblioteca"),
                            (View::Albums, Icon::Disc, "Álbumes"),
                            (View::Artists, Icon::Person, "Artistas"),
                            (View::Queue, Icon::Queue, "Cola de reproducción"),
                            (View::YouTube, Icon::YouTube, "YouTube Music"),
                        ];
                        for (view, icon, label) in views {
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
                                RichText::new("Aún no hay playlists.")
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
                            let hover = ui.ctx().animate_bool_with_time(
                                response.id,
                                response.hovered(),
                                0.12,
                            );
                            if ui.is_rect_visible(rect) {
                                let painter = ui.painter();
                                if active || hover > 0.01 {
                                    painter.rect_filled(
                                        rect,
                                        8.0,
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
                            let trash = ui.interact(
                                trash_rect,
                                response.id.with("borrar"),
                                Sense::click(),
                            );

                            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                            if trash.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                actions.push(Action::DeletePlaylist(index));
                            } else if response.clicked() {
                                actions.push(Action::OpenPlaylist(index));
                            }
                        }

                        ui.add_space(6.0);
                        egui::Frame::new()
                            .fill(self.theme.background)
                            .corner_radius(egui::CornerRadius::same(10))
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let width = (ui.available_width() - 26.0).max(60.0);
                                    let response = ui.add(
                                        egui::TextEdit::singleline(&mut self.new_playlist_name)
                                            .hint_text("Nueva playlist…")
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
                                RichText::new("AÑADIR MÚSICA")
                                    .size(9.0)
                                    .color(self.theme.text_secondary),
                            );
                        });
                        ui.add_space(4.0);
                        if ui.button("Escanear carpetas").clicked() {
                            actions.push(Action::ScanDefault);
                        }
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.path_input)
                                .hint_text("Ruta de una carpeta…")
                                .desired_width(f32::INFINITY),
                        );
                        let enter = response.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if enter && !self.path_input.trim().is_empty() {
                            actions.push(Action::AddFolder(self.path_input.clone()));
                            self.path_input.clear();
                        }

                        ui.add_space(6.0);
                        if self.repair_rx.is_some() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(format!(
                                        "Reparando {}/{}",
                                        self.repair_done, self.repair_total
                                    ))
                                    .size(10.0)
                                    .color(self.theme.text_secondary),
                                );
                            });
                        } else if ui
                            .add_enabled(
                                self.yt_ok,
                                egui::Button::new("Reparar títulos de YouTube"),
                            )
                            .clicked()
                        {
                            actions.push(Action::RepairYtTitles);
                        }

                        if !self.audio_ok {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Sin dispositivo de audio.")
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
                            );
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
            .unwrap_or_else(|| String::from("Sin reproducción"));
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
                        let (cover_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(54.0), Sense::hover());
                        draw_cover(ui.painter(), cover_rect, cover, seed, 11.0);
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
                        ui.horizontal(|ui| {
                            // Centrar el bloque de controles en su columna.
                            let row_width = 22.0 + 38.0 + 22.0 + 18.0 + 3.0 * 12.0;
                            ui.add_space(((ui.available_width() - row_width) * 0.5).max(0.0));
                            if super::icon_button(ui, Icon::Prev, 22.0, self.theme.text, false)
                                .on_hover_text("Anterior")
                                .clicked()
                            {
                                actions.push(Action::Prev);
                            }
                            if super::play_button(
                                ui,
                                playing,
                                self.theme.accent,
                                self.theme.background,
                            )
                            .clicked()
                            {
                                actions.push(Action::PlayPause);
                            }
                            if super::icon_button(ui, Icon::Next, 22.0, self.theme.text, false)
                                .on_hover_text("Siguiente")
                                .clicked()
                            {
                                actions.push(Action::Next);
                            }
                            if super::icon_button(
                                ui,
                                Icon::Stop,
                                18.0,
                                self.theme.text_secondary,
                                false,
                            )
                            .on_hover_text("Detener")
                            .clicked()
                            {
                                actions.push(Action::Stop);
                            }
                        });

                        ui.add_space(6.0);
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
                            if let Some(value) = seek_bar(ui, fraction, bar_width, &self.theme) {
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
                        if let Some(value) = seek_bar(ui, volume, slider_width, &self.theme) {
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
                        .on_hover_text(format!(
                            "Repetir: {} · clic para cambiar",
                            loop_mode.label()
                        ))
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
                        .on_hover_text("Aleatorio")
                        .clicked()
                        {
                            actions.push(Action::ToggleShuffle);
                        }

                        let eq_on = self.eq.lock().unwrap_or_else(|e| e.into_inner()).enabled;
                        if super::icon_button(
                            ui,
                            Icon::Equalizer,
                            20.0,
                            if eq_on {
                                self.theme.accent
                            } else {
                                self.theme.text_secondary
                            },
                            eq_on,
                        )
                        .on_hover_text("Ecualizador y fundido cruzado")
                        .clicked()
                        {
                            self.eq_window = !self.eq_window;
                        }
                    },
                );
            });
    }

    // -- Contenido -----------------------------------------------------------

    fn ui_content(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let view = self.view.clone();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.theme.background)
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| match &view {
                        View::Library => self.ui_library(ui, actions),
                        View::Albums => self.ui_albums(ui, actions),
                        View::Artists => self.ui_artists(ui, actions),
                        View::Album(album) => self.ui_album_detail(ui, album, actions),
                        View::Artist(artist) => self.ui_artist_detail(ui, artist, actions),
                        View::Queue => self.ui_queue(ui, actions),
                        View::YouTube => self.ui_youtube(ui, actions),
                        View::Playlist(index) => self.ui_playlist(ui, *index, actions),
                    });
            });
    }

    /// Cabecera con portada grande, título y acciones.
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
        let width = ui.available_width();
        let cover_size = self.theme.cover_size;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(width, cover_size + 48.0), Sense::hover());
        // En temas claros, el acento se aclara hacia blanco: oscurecerlo deja
        // un degradado grisáceo que rompe con el resto de la paleta.
        let glow = if self.settings.kind.is_light() {
            super::tint(self.theme.accent, 0.78)
        } else {
            self.theme.accent.gamma_multiply(0.38)
        };
        gradient_block(ui.painter(), rect, self.theme.card_background, glow, 16.0);

        let inner = rect.shrink2(Vec2::new(20.0, 18.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                let size = Vec2::splat(cover_size);
                match cover {
                    Some(id) => {
                        ui.add(
                            egui::Image::from_texture(egui::load::SizedTexture::new(id, size))
                                .corner_radius(egui::CornerRadius::same(14))
                                .fit_to_exact_size(size),
                        );
                    }
                    None => {
                        let (cover_rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        draw_cover(ui.painter(), cover_rect, None, seed, 14.0);
                    }
                }

                ui.add_space(self.theme.spacing + 8.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(kicker).size(9.0).color(self.theme.accent));
                    ui.add_space(2.0);
                    ui.label(RichText::new(title).size(30.0).strong());
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(subtitle)
                            .size(11.0)
                            .color(self.theme.text_secondary),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            if super::play_button(
                                ui,
                                false,
                                self.theme.accent,
                                self.theme.background,
                            )
                            .on_hover_text("Reproducir")
                            .clicked()
                            {
                                actions.push(primary());
                            }
                            if super::icon_button(
                                ui,
                                Icon::Shuffle,
                                22.0,
                                self.theme.accent_secondary,
                                false,
                            )
                            .on_hover_text("Reproducir en aleatorio")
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

    fn ui_library(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let rows = self.library_rows();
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
            "{} canciones · {}",
            self.st.library.len(),
            fmt_time(total)
        );
        let title = if self.filter.trim().is_empty() {
            "Mi música"
        } else {
            "Resultados"
        };

        let enabled = first.is_some();
        let first_index = first.unwrap_or(0);
        self.hero(
            ui,
            "BIBLIOTECA",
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
                    RichText::new("Todavía no hay canciones guardadas.")
                        .size(13.0)
                        .color(self.theme.text_secondary),
                );
                ui.add_space(6.0);
                if ui.button("Escanear carpetas").clicked() {
                    actions.push(Action::ScanDefault);
                }
            });
            return;
        }

        if rows.is_empty() {
            ui.label(
                RichText::new("Ninguna canción coincide con la búsqueda.")
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }

        self.track_list(ui, &rows, actions);
    }

    fn ui_playlist(&mut self, ui: &mut egui::Ui, index: usize, actions: &mut Vec<Action>) {
        let Some(playlist) = self.playlists.get(index).cloned() else {
            self.view = View::Library;
            return;
        };

        let mut rows = Vec::new();
        let mut total = 0.0;
        for (track, path) in playlist.paths.iter().enumerate() {
            if let Some(lib_idx) = self.st.library.iter().position(|e| &e.path == path) {
                if let Some(entry) = self.st.library.get(lib_idx) {
                    total += entry.duration_secs;
                    rows.push(TrackRow {
                        title: entry.title.clone(),
                        artist: if entry.artist.is_empty() {
                            String::from("Desconocido")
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
                    });
                }
            }
        }

        let cover = rows.first().and_then(|row| row.thumb);
        let subtitle = format!("{} pistas · {}", rows.len(), fmt_time(total));
        let enabled = !rows.is_empty();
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
            ui.label(
                RichText::new(
                    "Esta playlist está vacía. Añade canciones desde la Biblioteca con el botón + de cada fila.",
                )
                .size(12.0)
                .color(self.theme.text_secondary),
            );
            return;
        }

        self.track_list(ui, &rows, actions);
    }

    fn ui_queue(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let mut rows = Vec::new();
        let mut total = 0.0;
        for (position, &lib_idx) in self.st.queue.clone().iter().enumerate() {
            if let Some(entry) = self.st.library.get(lib_idx) {
                total += entry.duration_secs;
                rows.push(TrackRow {
                    title: entry.title.clone(),
                    artist: if entry.artist.is_empty() {
                        String::from("Desconocido")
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
                });
            }
        }

        let cover = self.st.cover.as_ref().map(|texture| texture.id());
        let subtitle = format!("{} pistas · {}", rows.len(), fmt_time(total));
        let enabled = !rows.is_empty();
        self.hero(
            ui,
            "COLA DE REPRODUCCIÓN",
            "Lo que sigue",
            &subtitle,
            cover,
            rows.first().map(|row| row.seed).unwrap_or(5),
            || Action::Select(0),
            enabled,
            actions,
        );

        if rows.is_empty() {
            ui.label(
                RichText::new("La cola está vacía.")
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }

        ui.horizontal(|ui| {
            if ui.button("Vaciar cola").clicked() {
                actions.push(Action::ClearQueue);
            }
        });
        ui.add_space(8.0);
        self.track_list(ui, &rows, actions);
    }

    fn ui_youtube(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let subtitle = if self.yt_ok {
            "Busca o pega un enlace para descargar canciones"
        } else {
            "yt-dlp no está instalado: no se puede buscar"
        };
        self.hero(
            ui,
            "YOUTUBE MUSIC",
            "Buscar y descargar",
            subtitle,
            None,
            23,
            || Action::SearchYt,
            self.yt_ok && !self.search_input.trim().is_empty(),
            actions,
        );

        if !self.yt_ok {
            ui.label(
                RichText::new("Instala yt-dlp (por ejemplo `sudo apt install yt-dlp`) para usarlo.")
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }

        ui.horizontal(|ui| {
            let width = (ui.available_width() - 190.0).max(160.0);
            egui::Frame::new()
                .fill(self.theme.card_background)
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                        paint_icon(ui.painter(), rect, Icon::Search, self.theme.text_secondary);
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.search_input)
                                .hint_text("Canción o artista…")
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
            if ui
                .add_enabled(
                    !self.search_input.trim().is_empty(),
                    egui::Button::new("Buscar"),
                )
                .clicked()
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
            ui.add(
                egui::TextEdit::singleline(&mut self.import_input)
                    .hint_text("Enlace de playlist o álbum…")
                    .desired_width(width),
            );
            let can_import = self.import_rx.is_none() && !self.import_input.trim().is_empty();
            if ui
                .add_enabled(can_import, egui::Button::new("Importar"))
                .clicked()
            {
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
            }
        });

        ui.add_space(12.0);

        if self.search_results.is_empty() {
            ui.label(
                RichText::new("Los resultados de búsqueda aparecerán aquí.")
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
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
                secs: 0.0,
                thumb: None,
                seed: text_seed(&result.id),
                lib_idx: None,
                target: RowTarget::Yt(index),
                queue_pos: None,
            })
            .collect();

        self.track_list(ui, &rows, actions);
    }

    // -- Lista de pistas -----------------------------------------------------

    fn library_rows(&self) -> Vec<TrackRow> {
        let needle = self.filter.trim().to_lowercase();
        self.st
            .library
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                needle.is_empty()
                    || entry.title.to_lowercase().contains(&needle)
                    || entry.artist.to_lowercase().contains(&needle)
                    || entry.album.to_lowercase().contains(&needle)
            })
            .map(|(index, entry)| TrackRow {
                title: entry.title.clone(),
                artist: if entry.artist.is_empty() {
                    String::from("Desconocido")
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
            })
            .collect()
    }

    // -- Álbumes y artistas --------------------------------------------------

    /// Agrupa la biblioteca por álbum; el nombre del grupo es también su clave.
    fn album_groups(&self) -> Vec<(String, String, Vec<usize>)> {
        let mut groups: Vec<(String, String, Vec<usize>)> = Vec::new();
        for (index, entry) in self.st.library.iter().enumerate() {
            let album = album_label(entry);
            let artist = if entry.artist.trim().is_empty() {
                String::from("Desconocido")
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
        groups
    }

    /// Agrupa la biblioteca por artista, de más a menos canciones.
    fn artist_groups(&self) -> Vec<(String, Vec<usize>)> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (index, entry) in self.st.library.iter().enumerate() {
            let artist = if entry.artist.trim().is_empty() {
                String::from("Desconocido")
            } else {
                entry.artist.trim().to_string()
            };
            match groups.iter_mut().find(|(name, _)| *name == artist) {
                Some((_, indices)) => indices.push(index),
                None => groups.push((artist, vec![index])),
            }
        }
        groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        groups
    }

    /// Filas de lista para una selección de índices de la biblioteca.
    fn rows_for(&self, indices: &[usize]) -> Vec<TrackRow> {
        indices
            .iter()
            .filter_map(|&index| {
                let entry = self.st.library.get(index)?;
                Some(TrackRow {
                    title: entry.title.clone(),
                    artist: if entry.artist.is_empty() {
                        String::from("Desconocido")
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
                })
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
                    let hover = ui
                        .ctx()
                        .animate_bool_with_time(response.id, response.hovered(), 0.12);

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
        let all: Vec<usize> = (0..self.st.library.len()).collect();
        let cover = groups.first().map(|(_, _, indices)| self.thumb_of(indices)).unwrap_or(None);
        let seed = groups.first().map(|(_, _, indices)| self.seed_of(indices)).unwrap_or(9);
        let enabled = !self.st.library.is_empty();
        self.hero(
            ui,
            "ÁLBUMES",
            "Tus álbumes",
            &format!("{} álbumes · {}", groups.len(), fmt_time(total_secs)),
            cover,
            seed,
            || Action::PlayCollection(all.clone()),
            enabled,
            actions,
        );

        if groups.is_empty() {
            ui.label(
                RichText::new("Añade música para ver tus álbumes agrupados.")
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
                let subtitle = format!("{} canciones", indices.len());
                (name, subtitle, indices)
            })
            .collect();
        let all: Vec<usize> = (0..self.st.library.len()).collect();
        let cover = groups.first().map(|(_, _, indices)| self.thumb_of(indices)).unwrap_or(None);
        let seed = groups.first().map(|(_, _, indices)| self.seed_of(indices)).unwrap_or(13);
        let enabled = !self.st.library.is_empty();
        self.hero(
            ui,
            "ARTISTAS",
            "Tus artistas",
            &format!("{} artistas", groups.len()),
            cover,
            seed,
            || Action::PlayCollection(all.clone()),
            enabled,
            actions,
        );

        if groups.is_empty() {
            ui.label(
                RichText::new("Añade música para ver tus artistas.")
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }
        self.groups_grid(ui, &groups, false, actions);
    }

    fn ui_album_detail(&mut self, ui: &mut egui::Ui, album: &str, actions: &mut Vec<Action>) {
        if ui.button("Volver a álbumes").clicked() {
            actions.push(Action::SetView(View::Albums));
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
            "ÁLBUM",
            album,
            &format!("{artist} · {} pistas · {}", rows.len(), fmt_time(total)),
            cover,
            seed,
            || Action::PlayCollection(indices.clone()),
            enabled,
            actions,
        );

        if rows.is_empty() {
            ui.label(
                RichText::new("Este álbum no tiene pistas disponibles.")
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            return;
        }
        self.track_list(ui, &rows, actions);
    }

    fn ui_artist_detail(&mut self, ui: &mut egui::Ui, artist: &str, actions: &mut Vec<Action>) {
        if ui.button("Volver a artistas").clicked() {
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
                    artist == "Desconocido"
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
            "ARTISTA",
            artist,
            &format!(
                "{} canciones · {albums} álbumes · {}",
                rows.len(),
                fmt_time(total)
            ),
            cover,
            seed,
            || Action::PlayCollection(indices.clone()),
            enabled,
            actions,
        );

        if rows.is_empty() {
            ui.label(
                RichText::new("Este artista no tiene pistas disponibles.")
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
        let mut changed = false;

        egui::Window::new("Audio")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(330.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("ECUALIZADOR")
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
                if ui.checkbox(&mut settings.enabled, "Activar ecualizador").changed() {
                    changed = true;
                }
                ui.add_space(8.0);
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
                            RichText::new("PREAJUSTES")
                                .size(9.0)
                                .color(self.theme.text_secondary),
                        );
                        for (name, values) in [
                            ("Plano", [0.0; 5]),
                            ("Graves", [7.0, 4.0, 0.0, -1.0, -2.0]),
                            ("Voz", [-3.0, -1.0, 3.0, 4.0, 1.0]),
                            ("Rock", [5.0, 2.0, -2.0, 2.0, 5.0]),
                        ] {
                            if ui.button(name).clicked() {
                                gains = values;
                                changed = true;
                            }
                        }
                    });
                });
                ui.add_space(10.0);
                ui.label(
                    RichText::new("FUNDIDO CRUZADO")
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
                if ui
                    .add(
                        egui::Slider::new(&mut crossfade, 0.0..=12.0)
                            .max_decimals(0)
                            .suffix(" s")
                            .text("Entre pistas"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(
                    RichText::new(if crossfade < 0.5 {
                        String::from("Desactivado")
                    } else {
                        format!("Se mezclan {crossfade:.0} s al final de cada pista.")
                    })
                    .size(9.5)
                    .color(self.theme.text_secondary),
                );
            });

        if changed {
            settings.gains = gains;
            *self.eq.lock().unwrap_or_else(|error| error.into_inner()) = settings;
            self.crossfade_secs = crossfade;
            save_audio_settings(&settings, crossfade);
        }
        self.eq_window = open;
    }

    /// Ventana de apariencia: tema base, color de acento y densidad.
    fn ui_appearance_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if !self.appearance_window {
            return;
        }
        let mut open = true;
        egui::Window::new("Apariencia")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(346.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("TEMA")
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for kind in ThemeKind::ALL {
                        if appearance_chip(
                            ui,
                            kind.label(),
                            self.settings.kind == kind,
                            self.theme.accent,
                            &self.theme,
                        )
                        .clicked()
                        {
                            actions.push(Action::SetThemeKind(kind));
                        }
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    RichText::new("COLOR DE ACENTO")
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (index, palette) in ACCENTS.iter().enumerate() {
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                        let painter = ui.painter();
                        let accent = Color32::from_rgb(
                            palette.accent.0,
                            palette.accent.1,
                            palette.accent.2,
                        );
                        let secondary = Color32::from_rgb(
                            palette.secondary.0,
                            palette.secondary.1,
                            palette.secondary.2,
                        );
                        painter.circle_filled(rect.center(), 11.5, accent);
                        painter.circle_filled(rect.center(), 5.0, secondary);
                        if self.settings.accent == index {
                            painter.circle_stroke(
                                rect.center(),
                                14.0,
                                egui::Stroke::new(1.6_f32, self.theme.text),
                            );
                        }
                        if response.on_hover_text(palette.name).clicked() {
                            actions.push(Action::SetAccent(index));
                        }
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    RichText::new("DENSIDAD")
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for density in Density::ALL {
                        if appearance_chip(
                            ui,
                            density.label(),
                            self.settings.density == density,
                            self.theme.accent,
                            &self.theme,
                        )
                        .clicked()
                        {
                            actions.push(Action::SetDensity(density));
                        }
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    RichText::new("Los cambios se aplican al instante y se guardan solos.")
                        .size(9.0)
                        .color(self.theme.text_secondary),
                );
            });
        self.appearance_window = open;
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
        let current_lib = self.st.queue.get(self.st.queue_position).copied();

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
                "TÍTULO",
                font.clone(),
                color,
            );
            if show_album {
                painter.text(
                    egui::pos2(header.right() - 150.0, header.center().y),
                    Align2::LEFT_CENTER,
                    "ÁLBUM",
                    font.clone(),
                    color,
                );
            }
            painter.text(
                egui::pos2(
                    if queue_view {
                        header.right() - 86.0
                    } else {
                        header.right() - 40.0
                    },
                    header.center().y,
                ),
                Align2::RIGHT_CENTER,
                "DURACIÓN",
                font,
                color,
            );
        }

        for (index, row) in rows.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(width, self.theme.row_height), Sense::click());
            let hover = ui
                .ctx()
                .animate_bool_with_time(response.id, response.hovered(), 0.10);
            let is_current = row.lib_idx.is_some() && row.lib_idx == current_lib;

            if ui.is_rect_visible(rect) {
                let painter = ui.painter();
                if is_current {
                    painter.rect_filled(rect, 10.0, self.theme.accent.gamma_multiply(0.15));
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
                draw_cover(painter, cover_rect, row.thumb, row.seed, 10.0);

                let title_color = if is_current {
                    self.theme.accent
                } else {
                    self.theme.text
                };
                let clip_right = if show_album {
                    rect.right() - 158.0
                } else if queue_view {
                    rect.right() - 72.0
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
                    painter.with_clip_rect(Rect::from_min_max(
                        egui::pos2(rect.right() - 150.0, rect.top()),
                        egui::pos2(rect.right() - 60.0, rect.bottom()),
                    ))
                    .text(
                        egui::pos2(rect.right() - 150.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &row.album,
                        FontId::proportional(10.5),
                        self.theme.text_secondary,
                    );
                }

                painter.text(
                    egui::pos2(
                        if row.queue_pos.is_some() {
                            rect.right() - 86.0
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
                        (56.0_f32, Icon::ArrowUp),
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
                    let plus_rect = Rect::from_center_size(
                        egui::pos2(rect.right() - 12.0, rect.center().y),
                        Vec2::splat(18.0),
                    );
                    let plus_hover = ui.ctx().animate_bool_with_time(
                        response.id.with("add"),
                        plus_rect.contains(
                            ui.input(|i| i.pointer.hover_pos()).unwrap_or_default(),
                        ),
                        0.10,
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
                        ui.interact(plus_rect, response.id.with("add-click"), Sense::click());
                    if plus_response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        match row.lib_idx {
                            Some(lib) => actions.push(Action::AddToPlaylist(lib)),
                            None => actions.push(self.row_action(row.target)),
                        }
                    } else if response.clicked() {
                        actions.push(self.row_action(row.target));
                    }
                }
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        }
    }
}
