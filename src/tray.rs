//! Mini-reproductor en la bandeja del sistema.
//!
//! En Linux usa el backend `ksni` de `tray-icon` (StatusNotifierItem por
//! D-Bus, sin GTK); en Windows usa el icono normal de la bandeja. Si el
//! escritorio no tiene bandeja, `start` devuelve `None` y la app sigue igual.

use super::Action;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Icono y menú de la bandeja. Se conserva vivo mientras la app funciona.
pub struct Tray {
    _icon: TrayIcon,
    show: MenuItem,
    prev: MenuItem,
    toggle: MenuItem,
    next: MenuItem,
    quit: MenuItem,
}

impl Tray {
    /// Crea el icono con su menú. Devuelve `None` si no hay bandeja.
    pub fn start() -> Option<Self> {
        let menu = Menu::new();
        let show = MenuItem::with_id("tray-show", crate::i18n::tr("Mostrar APOLO"), true, None);
        let prev = MenuItem::with_id("tray-prev", crate::i18n::tr("Anterior"), true, None);
        let toggle = MenuItem::with_id("tray-toggle", "Reproducir/Pausa", true, None);
        let next = MenuItem::with_id("tray-next", crate::i18n::tr("Siguiente"), true, None);
        let quit = MenuItem::with_id("tray-quit", crate::i18n::tr("Salir"), true, None);
        let separator = PredefinedMenuItem::separator();
        menu.append_items(&[&show, &prev, &toggle, &next, &separator, &quit])
            .ok()?;
        let icon = build_icon()?;
        let icon = TrayIconBuilder::new()
            .with_tooltip("APOLO")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .build()
            .ok()?;
        Some(Self {
            _icon: icon,
            show,
            prev,
            toggle,
            next,
            quit,
        })
    }

    /// Cambia la etiqueta del botón según el estado de reproducción.
    pub fn set_playing(&self, playing: bool) {
        self.toggle
            .set_text(if playing { crate::i18n::tr("Pausa") } else { crate::i18n::tr("Reproducir") });
    }

    /// Recoge los clics del icono y del menú y los convierte en acciones.
    /// Un clic en el icono o en «Mostrar APOLO» pone `show_window` en `true`.
    pub fn poll(&self, actions: &mut Vec<Action>, show_window: &mut bool) {
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                *show_window = true;
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.show.id() {
                *show_window = true;
            } else if event.id == self.prev.id() {
                actions.push(Action::Prev);
            } else if event.id == self.toggle.id() {
                actions.push(Action::PlayPause);
            } else if event.id == self.next.id() {
                actions.push(Action::Next);
            } else if event.id == self.quit.id() {
                actions.push(Action::Quit);
            }
        }
    }
}

/// Icono de la bandeja a partir del logo incrustado (32×32 RGBA).
fn build_icon() -> Option<Icon> {
    let image = image::load_from_memory(include_bytes!("../assets/apolo-logo.png")).ok()?;
    let rgba = image
        .resize(32, 32, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let (width, height) = rgba.dimensions();
    Icon::from_rgba(rgba.into_raw(), width, height).ok()
}
