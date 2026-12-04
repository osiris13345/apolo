//! Pantallas del layout móvil, siguiendo la maqueta de `mockup-movil/`.
//!
//! Escritorio y móvil comparten datos (`App`) y acciones; aquí solo cambia cómo
//! se colocan: una columna, mini reproductor y barra inferior con cuatro
//! pestañas. Las vistas de álbum, artista y playlist siguen siendo las de
//! escritorio, con un botón «‹ Atrás» para volver.

use super::{
    accent_swatches, appearance_chip, density_chips, draw_cover, path_seed, safe_insets,
    seek_bar, theme_chips, TrackRow, MOBILE_MAX_WIDTH,
};
use crate::{
    fmt_time, icon_button_at, play_button_at, Action, App, CustomTheme, Icon, MobileTab, View,
};
use egui::{Align, Align2, Color32, FontId, Rect, RichText, Sense, Vec2};

/// Datos de la pista en curso, para no repetir la misma cadena de `map` en el
/// mini reproductor y en «Ahora suena».
struct NowInfo {
    title: String,
    artist: String,
    album: String,
    cover: Option<egui::TextureId>,
    seed: u64,
    playing: bool,
    elapsed: f64,
    duration: f64,
}

impl App {
    fn now_info(&self) -> NowInfo {
        let current = self.st.current();
        NowInfo {
            title: current
                .map(|entry| entry.title.clone())
                .unwrap_or_else(|| String::from("Sin reproducción")),
            artist: current
                .map(|entry| entry.artist.trim().to_string())
                .filter(|artist| !artist.is_empty())
                .unwrap_or_else(|| String::from("Desconocido")),
            album: current
                .map(|entry| entry.album.trim().to_string())
                .unwrap_or_default(),
            cover: self.st.cover.as_ref().map(|texture| texture.id()),
            seed: current.map(|entry| path_seed(&entry.path)).unwrap_or(3),
            playing: self.st.playing,
            elapsed: self.st.elapsed(),
            duration: self.st.duration(),
        }
    }

    // -- Estructura ----------------------------------------------------------

    /// Dibuja el layout del móvil. Devuelve `false` si la ventana es ancha y le
    /// toca el layout de escritorio.
    pub(crate) fn ui_mobile(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) -> bool {
        if ctx.content_rect().width() >= MOBILE_MAX_WIDTH {
            return false;
        }

        // Los avisos de confirmación (borrar, vaciar…) siguen siendo ventanas.
        self.ui_confirm_window(ctx, actions);
        let (safe_top, safe_bottom) = safe_insets(ctx);

        egui::TopBottomPanel::bottom("apolo_movil_nav")
            .frame(
                egui::Frame::new()
                    .fill(self.theme.surface)
                    .inner_margin(egui::Margin {
                        left: 12,
                        right: 12,
                        top: 8,
                        bottom: (8.0 + safe_bottom).round() as i8,
                    }),
            )
            .show(ctx, |ui| {
                self.ui_mini_player(ui, actions);
                ui.add_space(8.0);
                self.ui_mobile_tabs(ui);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.theme.background)
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: (14.0 + safe_top).round() as i8,
                        bottom: 14,
                    }),
            )
            .show(ctx, |ui| {
                self.paint_background(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| {
                        match self.mobile_tab {
                            MobileTab::Inicio => {
                                if matches!(self.view, View::Home) {
                                    self.ui_home_mobile(ui, actions);
                                } else {
                                    self.ui_mobile_back(ui);
                                    self.ui_view(ui, actions);
                                }
                            }
                            MobileTab::Biblioteca => match self.view {
                                View::Library | View::Albums | View::Artists => {
                                    self.ui_library_mobile(ui, actions)
                                }
                                _ => {
                                    self.ui_mobile_back(ui);
                                    self.ui_view(ui, actions);
                                }
                            },
                            MobileTab::Cola => self.ui_now_playing(ui, actions),
                            MobileTab::Ajustes => self.ui_mobile_settings(ui, actions),
                        }
                    });
            });
        true
    }

    /// Botón atrás de Android: de una ficha a la raíz de la pestaña, y de
    /// Colección/Ajustes a Inicio.
    pub(crate) fn go_back(&mut self) -> bool {
        if !matches!(
            self.view,
            View::Home | View::Library | View::Albums | View::Artists
        ) {
            let root = self.tab_root();
            self.view = root;
            return true;
        }
        if matches!(self.view, View::Albums | View::Artists) {
            self.view = View::Library;
            return true;
        }
        if !matches!(self.mobile_tab, MobileTab::Inicio) {
            self.mobile_tab = MobileTab::Inicio;
            self.view = View::Home;
            return true;
        }
        false
    }

    fn tab_root(&self) -> View {
        match self.mobile_tab {
            MobileTab::Inicio => View::Home,
            _ => View::Library,
        }
    }

    fn ui_mobile_back(&mut self, ui: &mut egui::Ui) {
        if appearance_chip(ui, "‹ Atrás", false, self.theme.accent, &self.theme).clicked() {
            self.go_back();
        }
        ui.add_space(10.0);
    }

    // -- Barra inferior ------------------------------------------------------

    fn ui_mobile_tabs(&mut self, ui: &mut egui::Ui) {
        let tabs = [
            (MobileTab::Inicio, Icon::Home, "Inicio"),
            (MobileTab::Biblioteca, Icon::Library, "Biblioteca"),
            (MobileTab::Cola, Icon::Queue, "Cola"),
            (MobileTab::Ajustes, Icon::Palette, "Ajustes"),
        ];
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 56.0), Sense::hover());
        let slot = width / tabs.len() as f32;

        for (index, (tab, icon, label)) in tabs.iter().enumerate() {
            let tab_rect = Rect::from_min_size(
                egui::pos2(rect.left() + slot * index as f32, rect.top()),
                Vec2::new(slot, rect.height()),
            );
            let response =
                ui.interact(tab_rect, ui.id().with(("movil-tab", index)), Sense::click());
            let active = self.mobile_tab == *tab;
            let color = if active {
                self.theme.accent
            } else {
                self.theme.text_secondary
            };
            let painter = ui.painter();
            if active {
                painter.rect_filled(
                    Rect::from_center_size(
                        egui::pos2(tab_rect.center().x, tab_rect.top() + 1.0),
                        Vec2::new(slot * 0.34, 3.0),
                    ),
                    2.0,
                    self.theme.accent,
                );
            }
            painter.text(
                egui::pos2(tab_rect.center().x, tab_rect.top() + 44.0),
                Align2::CENTER_CENTER,
                *label,
                FontId::proportional(9.5),
                color,
            );
            let icon_rect = Rect::from_center_size(
                egui::pos2(tab_rect.center().x, tab_rect.top() + 24.0),
                Vec2::splat(21.0),
            );
            crate::paint_icon(painter, icon_rect, *icon, color);

            if response.clicked() {
                self.mobile_tab = *tab;
                if matches!(*tab, MobileTab::Inicio | MobileTab::Biblioteca) {
                    let root = self.tab_root();
                    self.view = root;
                }
            }
        }
    }

    /// Mini reproductor: carátula, título y los tres botones del prototipo.
    fn ui_mini_player(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let info = self.now_info();
        let width = ui.available_width();
        let (rect, row) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::click());
        ui.painter()
            .rect_filled(rect, 14.0, self.theme.card_background);
        if row.clicked() {
            self.mobile_tab = MobileTab::Cola;
        }

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(8.0, 7.0)))
                .layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                let (cover_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                draw_cover(ui.painter(), cover_rect, info.cover, info.seed, 9.0);
                ui.add_space(10.0);

                let text_width = (ui.available_width() - 128.0).max(30.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(text_width, 44.0),
                    egui::Layout::top_down(Align::Min),
                    |ui| {
                        ui.add_space(5.0);
                        ui.add(
                            egui::Label::new(RichText::new(&info.title).size(12.5).strong())
                                .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&info.artist)
                                    .size(9.5)
                                    .color(self.theme.text_secondary),
                            )
                            .truncate(),
                        );
                    },
                );

                let (prev_rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                if icon_button_at(
                    ui,
                    prev_rect,
                    ui.id().with("movil-prev"),
                    Icon::Prev,
                    self.theme.text,
                    false,
                )
                .clicked()
                {
                    actions.push(Action::Prev);
                }
                let (play_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                if play_button_at(
                    ui,
                    play_rect,
                    ui.id().with("movil-play"),
                    info.playing,
                    self.theme.accent,
                    self.theme.background,
                )
                .clicked()
                {
                    actions.push(Action::PlayPause);
                }
                let (next_rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                if icon_button_at(
                    ui,
                    next_rect,
                    ui.id().with("movil-next"),
                    Icon::Next,
                    self.theme.text,
                    false,
                )
                .clicked()
                {
                    actions.push(Action::Next);
                }
            },
        );
    }

    // -- Inicio --------------------------------------------------------------

    fn ui_home_mobile(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("APOLO").size(13.0).strong());
            ui.label(
                RichText::new(format!(
                    "{} · {}",
                    crate::APP_VERSION,
                    crate::APP_CODENAME
                ))
                .size(9.5)
                .color(self.theme.text_secondary),
            );
        });
        ui.add_space(8.0);
        self.mobile_search(ui);
        ui.add_space(14.0);

        self.mobile_now_card(ui, actions);

        let recent = self.recent_cards(8);
        if !recent.is_empty() {
            ui.add_space(18.0);
            if section_head(ui, &self.theme, "Escuchado hace poco", Some("Ver todo")) {
                self.view = View::History;
            }
            ui.add_space(8.0);
            egui::ScrollArea::horizontal()
                .scroll_bar_visibility(
                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for card in &recent {
                            if poster(
                                ui,
                                &self.theme,
                                108.0,
                                card.thumb,
                                card.seed,
                                &card.title,
                                &card.artist,
                            )
                            .clicked()
                            {
                                actions.push(Action::PlayLibrary(card.lib_idx.unwrap_or(0)));
                            }
                        }
                    });
                });
        }

        let albums = self.album_groups();
        if !albums.is_empty() {
            ui.add_space(18.0);
            if section_head(ui, &self.theme, "Álbumes", Some("Ver todo")) {
                self.mobile_tab = MobileTab::Biblioteca;
                self.view = View::Albums;
            }
            ui.add_space(8.0);
            self.album_grid(ui, &albums, 4);
        }

        if self.st.library.is_empty() {
            ui.add_space(18.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Todavía no hay canciones guardadas.")
                        .size(12.0)
                        .color(self.theme.text_secondary),
                );
                ui.add_space(6.0);
                if appearance_chip(
                    ui,
                    "Escanear carpetas",
                    false,
                    self.theme.accent,
                    &self.theme,
                )
                .clicked()
                {
                    actions.push(Action::ScanDefault);
                }
            });
        }
        ui.add_space(20.0);
    }

    /// Buscador redondeado del prototipo (lupa + campo sin marco).
    fn mobile_search(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 19.0, self.theme.card_background);
        crate::paint_icon(
            painter,
            Rect::from_center_size(
                egui::pos2(rect.left() + 22.0, rect.center().y),
                Vec2::splat(15.0),
            ),
            Icon::Search,
            self.theme.text_secondary,
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(40.0, 8.0)))
                .layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .frame(false)
                        .hint_text("Busca en tu música")
                        .desired_width(f32::INFINITY)
                        .text_color(self.theme.text),
                );
            },
        );
    }

    /// Tarjeta «Seguir escuchando» con la pista en curso.
    fn mobile_now_card(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let info = self.now_info();
        let has_track = self.st.current().is_some();
        let width = ui.available_width();
        let (rect, card) = ui.allocate_exact_size(Vec2::new(width, 104.0), Sense::click());
        ui.painter()
            .rect_filled(rect, 18.0, self.theme.card_background);
        if card.clicked() {
            self.mobile_tab = MobileTab::Cola;
        }

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(14.0, 12.0)))
                .layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                let (cover_rect, _) = ui.allocate_exact_size(Vec2::splat(80.0), Sense::hover());
                draw_cover(ui.painter(), cover_rect, info.cover, info.seed, 14.0);
                ui.add_space(14.0);

                ui.allocate_ui_with_layout(
                    Vec2::new((ui.available_width() - 60.0).max(40.0), 80.0),
                    egui::Layout::top_down(Align::Min),
                    |ui| {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(if has_track {
                                "SEGUIR ESCUCHANDO"
                            } else {
                                "EMPIEZA A ESCUCHAR"
                            })
                            .size(8.5)
                            .strong()
                            .color(self.theme.accent),
                        );
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(RichText::new(&info.title).size(14.5).strong())
                                .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&info.artist)
                                    .size(10.0)
                                    .color(self.theme.text_secondary),
                            )
                            .truncate(),
                        );
                    },
                );

                let (play_rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                if play_button_at(
                    ui,
                    play_rect,
                    ui.id().with("movil-card-play"),
                    info.playing,
                    self.theme.accent,
                    self.theme.background,
                )
                .clicked()
                {
                    if has_track {
                        actions.push(Action::PlayPause);
                    } else {
                        actions.push(Action::PlayLibrary(0));
                    }
                }
            },
        );
    }

    /// Últimas pistas escuchadas, sin repetir.
    fn recent_cards(&self, limit: usize) -> Vec<TrackRow> {
        let mut cards: Vec<(&crate::LibraryEntry, usize)> = Vec::new();
        for (_, path) in self.st.history.iter().rev() {
            if cards.len() >= limit {
                break;
            }
            if cards.iter().any(|(entry, _)| &entry.path == path) {
                continue;
            }
            if let Some((index, entry)) = self
                .st
                .library
                .iter()
                .enumerate()
                .find(|(_, entry)| &entry.path == path)
            {
                cards.push((entry, index));
            }
        }
        cards
            .into_iter()
            .map(|(entry, index)| TrackRow {
                title: entry.title.clone(),
                artist: if entry.artist.trim().is_empty() {
                    String::from("Desconocido")
                } else {
                    entry.artist.trim().to_string()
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
                target: super::RowTarget::Library(index),
                queue_pos: None,
                remove: None,
            })
            .collect()
    }

    /// Rejilla de álbumes a dos columnas, limitada a `limit` portadas.
    fn album_grid(
        &mut self,
        ui: &mut egui::Ui,
        albums: &[(String, String, Vec<usize>)],
        limit: usize,
    ) {
        let width = ui.available_width();
        let cell = (width - 12.0) / 2.0;
        let mut open: Option<String> = None;
        for chunk in albums.iter().take(limit).collect::<Vec<_>>().chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (name, artist, indices) in chunk {
                    let first = indices.first().and_then(|&i| self.st.library.get(i));
                    let cover = first.and_then(|entry| {
                        self.thumbs
                            .get(&entry.path)
                            .and_then(|texture| texture.as_ref())
                            .map(|texture| texture.id())
                    });
                    let seed = first.map(|entry| path_seed(&entry.path)).unwrap_or(11);
                    if poster(ui, &self.theme, cell, cover, seed, name, artist).clicked() {
                        open = Some(name.clone());
                    }
                }
            });
            ui.add_space(12.0);
        }
        if let Some(name) = open {
            self.view = View::Album(name);
        }
    }

    // -- Biblioteca ----------------------------------------------------------

    fn ui_library_mobile(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.label(RichText::new("Biblioteca").size(22.0).strong());
        ui.add_space(10.0);

        let current = match self.view {
            View::Albums => 1,
            View::Artists => 2,
            _ => 0,
        };
        let labels = ["Canciones", "Álbumes", "Artistas"];
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, 10.0, self.theme.card_background);
        let slot = width / labels.len() as f32;
        for (index, label) in labels.iter().enumerate() {
            let tab_rect = Rect::from_min_size(
                egui::pos2(rect.left() + slot * index as f32, rect.top() + 3.0),
                Vec2::new(slot, rect.height() - 6.0),
            );
            let response = ui.interact(
                tab_rect,
                ui.id().with(("movil-seg", index)),
                Sense::click(),
            );
            let on = index == current;
            if on {
                ui.painter()
                    .rect_filled(tab_rect, 8.0, self.theme.accent);
            }
            ui.painter().text(
                tab_rect.center(),
                Align2::CENTER_CENTER,
                *label,
                FontId::proportional(11.0),
                if on {
                    self.theme.background
                } else {
                    self.theme.text_secondary
                },
            );
            if response.clicked() && !on {
                self.view = match index {
                    1 => View::Albums,
                    2 => View::Artists,
                    _ => View::Library,
                };
            }
        }
        ui.add_space(12.0);

        match self.view {
            View::Albums => {
                let albums = self.album_groups();
                if albums.is_empty() {
                    self.empty_library(ui, actions);
                } else {
                    self.album_grid(ui, &albums, usize::MAX);
                }
            }
            View::Artists => {
                let artists = self.artist_groups();
                if artists.is_empty() {
                    self.empty_library(ui, actions);
                    return;
                }
                let mut open: Option<String> = None;
                for (name, indices) in artists {
                    let first = indices.first().and_then(|&i| self.st.library.get(i));
                    let cover = first.and_then(|entry| {
                        self.thumbs
                            .get(&entry.path)
                            .and_then(|texture| texture.as_ref())
                            .map(|texture| texture.id())
                    });
                    let seed = first.map(|entry| path_seed(&entry.path)).unwrap_or(7);
                    let trailing = format!("{} pistas", indices.len());
                    if track_row(
                        ui,
                        &self.theme,
                        cover,
                        seed,
                        &name,
                        "Álbumes y canciones",
                        &trailing,
                        false,
                    )
                    .clicked()
                    {
                        open = Some(name);
                    }
                }
                if let Some(name) = open {
                    self.view = View::Artist(name);
                }
            }
            _ => {
                let rows = self.library_rows();
                if rows.is_empty() {
                    self.empty_library(ui, actions);
                    return;
                }
                let current_lib = self.st.queue.get(self.st.queue_position).copied();
                for row in rows.iter().take(200) {
                    let active = row.lib_idx.is_some() && row.lib_idx == current_lib;
                    let response = track_row(
                        ui,
                        &self.theme,
                        row.thumb,
                        row.seed,
                        &row.title,
                        &row.artist,
                        &fmt_time(row.secs),
                        active,
                    );
                    if response.clicked() {
                        actions.push(self.row_action(row.target));
                    }
                }
            }
        }
    }

    fn empty_library(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Todavía no hay canciones guardadas.")
                    .size(12.0)
                    .color(self.theme.text_secondary),
            );
            ui.add_space(6.0);
            if appearance_chip(ui, "Escanear carpetas", false, self.theme.accent, &self.theme)
                .clicked()
            {
                actions.push(Action::ScanDefault);
            }
        });
    }

    // -- Ahora suena ---------------------------------------------------------

    fn ui_now_playing(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let info = self.now_info();
        let volume = self.st.volume;
        let loop_mode = self.loop_mode;
        let shuffle = self.shuffle;

        let size = ui.available_width().min(280.0);
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
            draw_cover(ui.painter(), rect, info.cover, info.seed, 18.0);
            ui.add_space(16.0);
            ui.add(egui::Label::new(RichText::new(&info.title).size(19.0).strong()).truncate());
            let mut subtitle = info.artist.clone();
            if !info.album.is_empty() {
                subtitle.push_str(" · ");
                subtitle.push_str(&info.album);
            }
            ui.add(
                egui::Label::new(
                    RichText::new(subtitle)
                        .size(11.5)
                        .color(self.theme.text_secondary),
                )
                .truncate(),
            );
        });

        // Progreso y tiempos, como en el prototipo.
        ui.add_space(14.0);
        let fraction = if info.duration > 0.0 {
            (info.elapsed / info.duration) as f32
        } else {
            0.0
        };
        if let Some(value) = seek_bar(ui, fraction, ui.available_width(), &self.theme, false) {
            actions.push(Action::Seek(value as f64 * info.duration));
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(fmt_time(info.elapsed))
                    .size(10.0)
                    .color(self.theme.text_secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(fmt_time(info.duration))
                        .size(10.0)
                        .color(self.theme.text_secondary),
                );
            });
        });

        ui.add_space(10.0);
        mobile_transport(
            ui,
            &self.theme,
            info.playing,
            shuffle,
            loop_mode,
            actions,
        );

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (vol_rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            crate::paint_icon(
                ui.painter(),
                vol_rect,
                Icon::Volume,
                self.theme.text_secondary,
            );
            ui.add_space(8.0);
            if let Some(value) =
                seek_bar(ui, volume, (ui.available_width() - 8.0).max(80.0), &self.theme, true)
            {
                actions.push(Action::SetVolume(value));
            }
        });

        // «A continuación»: la cola sin la pista en curso.
        let current_lib = self.st.queue.get(self.st.queue_position).copied();
        let rows: Vec<TrackRow> = self
            .queue_rows()
            .into_iter()
            .filter(|row| row.lib_idx != current_lib)
            .collect();
        if !rows.is_empty() {
            ui.add_space(20.0);
            section_head(ui, &self.theme, "A continuación", None);
            ui.add_space(6.0);
            for row in &rows {
                if track_row(
                    ui,
                    &self.theme,
                    row.thumb,
                    row.seed,
                    &row.title,
                    &row.artist,
                    &fmt_time(row.secs),
                    false,
                )
                .clicked()
                {
                    actions.push(Action::Select(row.queue_pos.unwrap_or(0)));
                }
            }
        }
    }

    // -- Ajustes -------------------------------------------------------------

    fn ui_mobile_settings(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.label(RichText::new("Ajustes").size(22.0).strong());
        ui.add_space(14.0);

        group_title(ui, &self.theme, "Tema");
        theme_chips(ui, &self.theme, self.settings.kind, actions);

        ui.add_space(16.0);
        group_title(ui, &self.theme, "Acento");
        accent_swatches(ui, &self.theme, self.settings.accent, actions);

        ui.add_space(16.0);
        group_title(ui, &self.theme, "Interfaz");
        density_chips(ui, &self.theme, self.settings.density, actions);

        ui.add_space(16.0);
        group_title(ui, &self.theme, "Reproducción");
        ui.horizontal(|ui| {
            let (vol_rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            crate::paint_icon(
                ui.painter(),
                vol_rect,
                Icon::Volume,
                self.theme.text_secondary,
            );
            ui.add_space(8.0);
            let mut volume = self.st.volume;
            if ui
                .add(egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false))
                .changed()
            {
                actions.push(Action::SetVolume(volume));
            }
            ui.label(
                RichText::new(format!("{} %", (volume * 100.0).round() as i32))
                    .size(10.5)
                    .color(self.theme.text_secondary),
            );
        });
        if setting_row(
            ui,
            &self.theme,
            "Ecualizador",
            "Graves, medios y agudos",
            "›",
        )
        .clicked()
        {
            self.eq_window = true;
        }
        if setting_row(
            ui,
            &self.theme,
            "Carpeta de música",
            "Escanea las carpetas del teléfono",
            "›",
        )
        .clicked()
        {
            actions.push(Action::ScanDefault);
        }

        ui.add_space(16.0);
        group_title(ui, &self.theme, "Fuera en la versión móvil");
        for (item, why) in [
            ("Atajos de teclado globales", "nada que enganchar en Android"),
            ("Discord Rich Presence", "sin socket IPC en el móvil"),
            ("YouTube Music (yt-dlp)", "no se pueden lanzar binarios"),
            ("MPRIS / D-Bus", "no existe en Android"),
            ("Tamaño y posición de ventana", "la app va a pantalla completa"),
        ] {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(item)
                        .size(11.0)
                        .strikethrough()
                        .color(self.theme.text_secondary),
                );
                ui.label(
                    RichText::new(why)
                        .size(9.5)
                        .color(self.theme.text_secondary.gamma_multiply(0.8)),
                );
            });
        }
        ui.add_space(10.0);
        group_title(ui, &self.theme, "Versión Android");
        ui.label(
            RichText::new(format!(
                "APOLO {} «{}» · móvil",
                crate::APP_VERSION,
                crate::APP_CODENAME
            ))
            .size(11.0)
            .color(self.theme.text),
        );
        ui.label(
            RichText::new("APK firmado con debug keystore · targetSdk 35 · minSdk 24")
                .size(9.5)
                .color(self.theme.text_secondary),
        );
        ui.add_space(6.0);
        for (item, why) in [
            ("Permiso MANAGE_EXTERNAL_STORAGE", "READ_MEDIA_AUDIO no dejaba leer /sdcard/Music"),
            ("Escaneo de /sdcard/Music", "reutiliza el modelo basado en rutas"),
            ("Decodificación y escaneo en hilos", "evita ANR con 150+ pistas"),
            ("Portadas: 4 por fotograma", "limita el trabajo de la interfaz"),
            ("Fuentes del sistema", "carga /system/fonts y .ttc (CJK)"),
        ] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(item).size(11.0).color(self.theme.text));
                ui.label(
                    RichText::new(format!("— {}", why))
                        .size(9.5)
                        .color(self.theme.text_secondary.gamma_multiply(0.8)),
                );
            });
        }
        ui.add_space(16.0);
    }
}

// ---------------------------------------------------------------------------
// Piezas reutilizadas
// ---------------------------------------------------------------------------

/// Título de sección con un enlace opcional a la derecha. Devuelve `true` si
/// se pulsó el enlace.
fn section_head(ui: &mut egui::Ui, theme: &CustomTheme, title: &str, link: Option<&str>) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(12.5).strong());
        let Some(link) = link else {
            return;
        };
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(
                    egui::Label::new(RichText::new(link).size(9.5).color(theme.text_secondary))
                        .sense(Sense::click()),
                )
                .clicked()
            {
                clicked = true;
            }
        });
    });
    clicked
}

fn group_title(ui: &mut egui::Ui, theme: &CustomTheme, title: &str) {
    ui.label(RichText::new(title).size(12.0).strong().color(theme.text));
    ui.add_space(8.0);
}

/// Escribe una línea recortada a `width` y devuelve lo que ocupa.
fn line(
    painter: &egui::Painter,
    at: egui::Pos2,
    text: &str,
    size: f32,
    color: Color32,
) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(size), color);
    let width = galley.size().x;
    painter.galley(at, galley, color);
    width
}

/// Portada cuadrada con título y subtítulo debajo (tarjetas y álbumes).
fn poster(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    width: f32,
    cover: Option<egui::TextureId>,
    seed: u64,
    title: &str,
    subtitle: &str,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, width + 36.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        draw_cover(
            &painter,
            Rect::from_min_size(rect.min, Vec2::splat(width)),
            cover,
            seed,
            14.0,
        );
        line(
            &painter,
            egui::pos2(rect.left(), rect.top() + width + 6.0),
            title,
            11.5,
            theme.text,
        );
        line(
            &painter,
            egui::pos2(rect.left(), rect.top() + width + 22.0),
            subtitle,
            9.5,
            theme.text_secondary,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Renglón de pista: carátula, título, artista, duración y, si suena, el
/// ecualizador.
fn track_row(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    thumb: Option<egui::TextureId>,
    seed: u64,
    title: &str,
    subtitle: &str,
    trailing: &str,
    active: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter().with_clip_rect(rect);
    if active {
        painter.rect_filled(rect, 12.0, theme.accent.gamma_multiply(0.14));
    } else if response.hovered() {
        painter.rect_filled(rect, 12.0, theme.card_background);
    }
    draw_cover(
        &painter,
        Rect::from_min_size(
            egui::pos2(rect.left() + 5.0, rect.top() + 6.0),
            Vec2::splat(46.0),
        ),
        thumb,
        seed,
        10.0,
    );

    let right = rect.right() - 10.0;
    let time_width = measure(&painter, trailing, 10.0);
    line(
        &painter,
        egui::pos2(right - time_width, rect.center().y - 6.0),
        trailing,
        10.0,
        theme.text_secondary,
    );
    if active {
        let bars = Rect::from_min_size(
            egui::pos2(
                right - time_width - 28.0,
                rect.center().y - 7.0,
            ),
            Vec2::new(20.0, 14.0),
        );
        super::mini_equalizer(&painter, bars, theme.accent, ui.input(|i| i.time) as f32);
    }

    let text_left = rect.left() + 61.0;
    line(
        &painter,
        egui::pos2(text_left, rect.top() + 9.0),
        title,
        12.5,
        theme.text,
    );
    line(
        &painter,
        egui::pos2(text_left, rect.top() + 28.0),
        subtitle,
        9.5,
        theme.text_secondary,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn measure(painter: &egui::Painter, text: &str, size: f32) -> f32 {
    painter
        .layout_no_wrap(text.to_owned(), FontId::proportional(size), Color32::WHITE)
        .size()
        .x
}

/// Fila de ajustes: título, descripción y valor a la derecha.
fn setting_row(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    title: &str,
    subtitle: &str,
    value: &str,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 52.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        if response.hovered() {
            painter.rect_filled(rect, 10.0, theme.card_background);
        }
        line(
            &painter,
            egui::pos2(rect.left() + 4.0, rect.top() + 10.0),
            title,
            12.5,
            theme.text,
        );
        line(
            &painter,
            egui::pos2(rect.left() + 4.0, rect.top() + 29.0),
            subtitle,
            9.5,
            theme.text_secondary,
        );
        let value_width = measure(&painter, value, 11.5);
        line(
            &painter,
            egui::pos2(rect.right() - 6.0 - value_width, rect.center().y - 7.0),
            value,
            11.5,
            theme.text_secondary,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Transporte del prototipo: aleatorio, anterior, play, siguiente y repetir.
fn mobile_transport(
    ui: &mut egui::Ui,
    theme: &CustomTheme,
    playing: bool,
    shuffle: bool,
    loop_mode: crate::LoopMode,
    actions: &mut Vec<Action>,
) {
    const SIDE: f32 = 40.0;
    const PLAY: f32 = 62.0;
    const GAP: f32 = 12.0;
    let (row, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 66.0), Sense::hover());
    let total = SIDE * 4.0 + PLAY + GAP * 4.0;
    let mut x = row.center().x - total * 0.5;
    let mut slot = |width: f32, gap: f32| {
        let rect = Rect::from_center_size(
            egui::pos2(x + width * 0.5, row.center().y),
            Vec2::splat(width),
        );
        x += width + gap;
        rect
    };
    let shuffle_rect = slot(SIDE, GAP);
    let prev_rect = slot(SIDE, GAP);
    let play_rect = slot(PLAY, GAP);
    let next_rect = slot(SIDE, GAP);
    let loop_rect = slot(SIDE, 0.0);
    drop(slot);

    let muted = theme.text_secondary;
    if icon_button_at(
        ui,
        shuffle_rect,
        ui.id().with("movil-shuffle"),
        Icon::Shuffle,
        if shuffle { theme.accent } else { muted },
        shuffle,
    )
    .clicked()
    {
        actions.push(Action::ToggleShuffle);
    }
    if icon_button_at(
        ui,
        prev_rect,
        ui.id().with("movil-prev"),
        Icon::Prev,
        theme.text,
        false,
    )
    .clicked()
    {
        actions.push(Action::Prev);
    }
    if play_button_at(
        ui,
        play_rect,
        ui.id().with("movil-now-play"),
        playing,
        theme.accent,
        theme.background,
    )
    .clicked()
    {
        actions.push(Action::PlayPause);
    }
    if icon_button_at(
        ui,
        next_rect,
        ui.id().with("movil-now-next"),
        Icon::Next,
        theme.text,
        false,
    )
    .clicked()
    {
        actions.push(Action::Next);
    }
    let loop_active = loop_mode != crate::LoopMode::Off;
    if icon_button_at(
        ui,
        loop_rect,
        ui.id().with("movil-loop"),
        Icon::from_loop(loop_mode),
        if loop_active { theme.accent } else { muted },
        loop_active,
    )
    .clicked()
    {
        actions.push(Action::CycleLoop);
    }
}
