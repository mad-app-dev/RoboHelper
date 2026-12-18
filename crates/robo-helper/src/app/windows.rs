//! Creating, sizing, placing and drawing the windows.

use std::time::{Duration, Instant};

use egui::Vec2;
use winit::dpi::{LogicalSize, PhysicalSize, Position, Size};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Icon, Window, WindowAttributes, WindowId, WindowLevel};

use robo_core::region::{Rect, Screen};

use super::App;
use crate::host::Host;
use crate::platform;
use crate::theme::{self, Look};
use crate::ui::buttons::ButtonsView;
use crate::ui::popups::{AddText, Loading, Message, Mini, Notification};
use crate::ui::response::{self, Response};
use crate::ui::services::Services;
use crate::ui::settings::{self, SettingsView};
use crate::ui::{services, Command, Shared};

const ICON_SIZE: u32 = 32;
/// Room for content to lay out in before its size is known.
const MEASURING: (f64, f64) = (1100.0, 800.0);
const CORNER_MARGIN: i32 = 16;
const READING_SCALE: f32 = 1.1;

pub(super) enum Role {
    Mini(Mini),
    AddText(AddText),
    Loading(Loading),
    Response(Box<Response>),
    Notification(Notification),
    Message(Message),
    Settings(Box<SettingsView>),
    Buttons(Box<ButtonsView>),
    Services(Box<Services>),
    /// The dimmed picture of one screen a region is chosen on.
    Overlay(Box<Overlay>),
}

pub(super) struct Overlay {
    pub screen: usize,
    pub texture: Option<egui::TextureHandle>,
}

/// Where a window appears.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// Like a context menu.
    Pointer,
    Centre,
    Corner,
}

impl Role {
    fn title(&self, shared: &Shared) -> String {
        let key = match self {
            Role::AddText(_) => "addText.title",
            Role::Loading(_) => "loading.title",
            Role::Response(_) => "response.title",
            Role::Settings(_) => "settings.title",
            Role::Buttons(view) => match view.kind {
                robo_core::buttons::ButtonKind::Text => "buttons.windowTitle",
                robo_core::buttons::ButtonKind::Image => "imageButtons.windowTitle",
            },
            Role::Services(_) => "services.windowTitle",
            Role::Message(_) => "error.title",
            Role::Mini(_) | Role::Notification(_) | Role::Overlay(_) => "app.name",
        };
        shared.tr(key)
    }

    fn place(&self) -> Place {
        match self {
            Role::Mini(_) => Place::Pointer,
            Role::Notification(_) => Place::Corner,
            _ => Place::Centre,
        }
    }

    fn scale(&self) -> f32 {
        match self {
            Role::Response(_) | Role::AddText(_) => READING_SCALE,
            _ => 1.0,
        }
    }

    fn attributes(&self, shared: &Shared) -> WindowAttributes {
        let attributes = Window::default_attributes()
            .with_title(self.title(shared))
            .with_window_icon(icon(shared.look.accent))
            .with_theme(Some(window_theme(shared.look)))
            .with_inner_size(LogicalSize::new(MEASURING.0, MEASURING.1))
            .with_resizable(false)
            .with_visible(false);
        let attributes = taskbar_icon(attributes, shared.settings.tray_icon_color);
        match self {
            Role::Mini(_) => skip_taskbar(floating(attributes)),
            Role::Notification(_) => skip_taskbar(floating(attributes).with_active(false)),
            Role::AddText(_) | Role::Loading(_) | Role::Response(_) => floating(attributes),
            Role::Message(_) => attributes.with_window_level(WindowLevel::AlwaysOnTop),
            Role::Buttons(_) | Role::Services(_) | Role::Settings(_) => attributes,
            Role::Overlay(_) => skip_taskbar(
                attributes
                    .with_decorations(false)
                    .with_window_level(WindowLevel::AlwaysOnTop),
            ),
        }
    }
}

/// A window without a title bar that stays above the others.
fn floating(attributes: WindowAttributes) -> WindowAttributes {
    let attributes = attributes
        .with_decorations(false)
        .with_window_level(WindowLevel::AlwaysOnTop);
    #[cfg(windows)]
    {
        use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows as _};
        attributes.with_corner_preference(CornerPreference::Round)
    }
    #[cfg(not(windows))]
    {
        attributes
    }
}

/// The title bar carries the accent colour, the taskbar the colour of the tray icon.
fn taskbar_icon(attributes: WindowAttributes, colour: u32) -> WindowAttributes {
    #[cfg(windows)]
    {
        use winit::platform::windows::WindowAttributesExtWindows as _;
        attributes.with_taskbar_icon(icon(colour))
    }
    #[cfg(not(windows))]
    {
        let _ = colour;
        attributes
    }
}

pub(super) struct Win {
    pub host: Host,
    pub role: Role,
    pub shown: bool,
    pub was_focused: bool,
    /// When the window closes by itself.
    pub expires: Option<Instant>,
    /// The tallest the content has been: an answer window grows and never shrinks.
    height: f32,
}

impl Win {
    pub fn restyle(&mut self, look: Look, icon_colour: u32) {
        look.apply(&self.host.egui, self.role.scale());
        let window = self.host.window();
        window.set_theme(Some(window_theme(look)));
        window.set_window_icon(icon(look.accent));
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowExtWindows as _;
            window.set_taskbar_icon(icon(icon_colour));
        }
        #[cfg(not(windows))]
        let _ = icon_colour;
        window.request_redraw();
    }

    /// A window that grew past the bottom of the screen is moved up.
    fn keep_on_screen(&self, event_loop: &ActiveEventLoop) {
        let window = self.host.window();
        let Ok(origin) = window.outer_position() else {
            return;
        };
        let unit = window.scale_factor() / desktop_scale(window.scale_factor());
        let desktop = |value: f64| (value / unit) as i32;
        let (x, y) = (desktop(origin.x.into()), desktop(origin.y.into()));
        let height = desktop(window.outer_size().height.into());
        let (area, _) = area(event_loop, (x, y));
        let top = lifted(y, height, area);
        if top != y {
            window.set_outer_position(desktop_position(x, top));
        }
    }

    /// Redraws, but no sooner than `interval` after the previous frame.
    pub fn redraw_after(&mut self, interval: Duration) {
        let due = self.host.painted_at + interval;
        if due <= Instant::now() {
            self.host.window().request_redraw();
        } else if self.host.repaint_at.is_none_or(|at| at > due) {
            self.host.repaint_at = Some(due);
        }
    }

    /// Whether a point of the desktop is on the window.
    pub fn contains(&self, point: (i32, i32)) -> bool {
        let window = self.host.window();
        let Ok(origin) = window.outer_position() else {
            return true;
        };
        let size = window.outer_size();
        let unit = desktop_scale(window.scale_factor());
        let physical = window.scale_factor() / unit;
        let desktop = |value: f64| (value / physical).round() as i32;
        Rect::new(
            desktop(origin.x.into()),
            desktop(origin.y.into()),
            desktop(size.width.into()),
            desktop(size.height.into()),
        )
        .contains(point)
    }

    /// Draws a frame; returns the content's wish for its size, in points.
    fn paint(&mut self, shared: &Shared, out: &mut Vec<Command>) -> Option<Vec2> {
        let role = &mut self.role;
        let mut wanted = None;
        self.host.render(|ui| {
            wanted = match role {
                Role::Mini(view) => Some(view.ui(ui, shared, out)),
                Role::AddText(view) => Some(view.ui(ui, shared, out)),
                Role::Loading(view) => Some(view.ui(ui, shared, out)),
                Role::Notification(view) => Some(view.ui(ui, shared, out)),
                Role::Message(view) => Some(view.ui(ui, shared, out)),
                Role::Buttons(view) => Some(view.ui(ui, shared, out)),
                Role::Services(view) => {
                    let size = view.ui(ui, shared, out);
                    Some(Vec2::new(services::WIDTH, size.y))
                }
                Role::Response(view) => Some(Vec2::new(response::WIDTH, view.ui(ui, shared, out))),
                Role::Settings(view) => Some(Vec2::new(settings::WIDTH, view.ui(ui, shared, out))),
                Role::Overlay(_) => None,
            };
        });
        if let Role::Response(view) = &mut self.role {
            if std::mem::take(&mut view.copy_selection) {
                self.host.pending.push(egui::Event::Copy);
                self.host.window().request_redraw();
            }
        }
        wanted
    }

    /// Resizes the window to what its content asked for.
    fn fit(&mut self, wanted: Vec2, available: f32) {
        let height = match &self.role {
            // Grows with the answer, up to most of the screen.
            Role::Response(_) => {
                let limit = (available * 0.7).max(response::MIN_HEIGHT);
                self.height = self.height.max(wanted.y.clamp(response::MIN_HEIGHT, limit));
                self.height
            }
            // Scrolls on a screen too low for it.
            Role::Settings(_) => wanted.y.min(available * 0.92),
            Role::Overlay(_) => return,
            _ => wanted.y,
        };
        let window = self.host.window();
        let scale = window.scale_factor();
        let size = window.inner_size().to_logical::<f64>(scale);
        let width = f64::from(wanted.x.ceil());
        let height = f64::from(height.ceil());
        if (size.width - width).abs() >= 1.0 || (size.height - height).abs() >= 1.0 {
            if let Some(applied) = window.request_inner_size(LogicalSize::new(width, height)) {
                self.host.resize(applied.width, applied.height);
            }
            self.host.window().request_redraw();
        }
    }
}

fn window_theme(look: Look) -> winit::window::Theme {
    if look.theme.is_dark() {
        winit::window::Theme::Dark
    } else {
        winit::window::Theme::Light
    }
}

fn icon(colour: u32) -> Option<Icon> {
    Icon::from_rgba(theme::app_icon(colour, ICON_SIZE), ICON_SIZE, ICON_SIZE).ok()
}

fn skip_taskbar(attributes: WindowAttributes) -> WindowAttributes {
    #[cfg(windows)]
    {
        use winit::platform::windows::WindowAttributesExtWindows as _;
        attributes.with_skip_taskbar(true)
    }
    #[cfg(not(windows))]
    {
        attributes
    }
}

/// How many desktop units a point takes: macOS counts the desktop in points, the others
/// in pixels.
fn desktop_scale(scale: f64) -> f64 {
    if cfg!(target_os = "macos") {
        1.0
    } else {
        scale
    }
}

pub(super) fn desktop_position(x: i32, y: i32) -> Position {
    if cfg!(target_os = "macos") {
        Position::Logical((x, y).into())
    } else {
        Position::Physical((x, y).into())
    }
}

pub(super) fn desktop_size(width: i32, height: i32) -> Size {
    let size = (width.max(1) as u32, height.max(1) as u32);
    if cfg!(target_os = "macos") {
        Size::Logical(LogicalSize::new(size.0.into(), size.1.into()))
    } else {
        Size::Physical(PhysicalSize::new(size.0, size.1))
    }
}

/// The usable part of the screen under the pointer, in desktop units, and its scale.
fn area(event_loop: &ActiveEventLoop, pointer: (i32, i32)) -> (Rect, f64) {
    let monitors: Vec<(Rect, f64)> = event_loop
        .available_monitors()
        .map(|monitor| {
            let scale = monitor.scale_factor();
            let unit = scale / desktop_scale(scale);
            let position = monitor.position();
            let size = monitor.size();
            let rect = Rect::new(
                (f64::from(position.x) / unit) as i32,
                (f64::from(position.y) / unit) as i32,
                (f64::from(size.width) / unit) as i32,
                (f64::from(size.height) / unit) as i32,
            );
            (rect, scale)
        })
        .collect();
    let (rect, scale) = monitors
        .iter()
        .find(|(rect, _)| rect.contains(pointer))
        .or_else(|| monitors.first())
        .copied()
        .unwrap_or((Rect::new(0, 0, 1280, 720), 1.0));
    (platform::work_area(pointer).unwrap_or(rect), scale)
}

/// The top edge of a window of this height that keeps it inside the area.
fn lifted(top: i32, height: i32, area: Rect) -> i32 {
    top.min(area.bottom() - height).max(area.y)
}

/// The corner to put a window of this size at.
fn placed(
    place: Place,
    area: Rect,
    pointer: (i32, i32),
    size: (i32, i32),
    margin: i32,
) -> (i32, i32) {
    let fit = |start: i32, low: i32, high: i32, length: i32| start.min(high - length).max(low);
    let (x, y) = match place {
        // Flipped to the other side of the pointer when it would not fit.
        Place::Pointer => {
            let x = if pointer.0 + size.0 > area.right() {
                pointer.0 - size.0
            } else {
                pointer.0
            };
            let y = if pointer.1 + size.1 > area.bottom() {
                pointer.1 - size.1
            } else {
                pointer.1
            };
            (x, y)
        }
        Place::Centre => (
            area.x + (area.width - size.0) / 2,
            area.y + (area.height - size.1) / 2,
        ),
        Place::Corner => (
            area.right() - size.0 - margin,
            area.bottom() - size.1 - margin,
        ),
    };
    (
        fit(x, area.x, area.right(), size.0),
        fit(y, area.y, area.bottom(), size.1),
    )
}

impl App {
    /// Creates a window, sizes it to its content, places it and shows it.
    pub(super) fn open(&mut self, event_loop: &ActiveEventLoop, role: Role) -> Option<WindowId> {
        let graphics = self.graphics.as_ref()?;
        let pointer = platform::pointer();
        let (area, scale) = area(event_loop, pointer);
        let attributes = role
            .attributes(&self.shared)
            // On the right screen from the start, so that it is measured at its scale.
            .with_position(desktop_position(area.x, area.y));
        let host = match Host::new(event_loop, graphics, attributes) {
            Ok(host) => host,
            Err(error) => {
                log::error!("a window could not be created: {error}");
                return None;
            }
        };
        self.shared.look.install(&host.egui, role.scale());
        let place = role.place();
        let mut win = Win {
            host,
            role,
            shown: false,
            was_focused: false,
            expires: None,
            height: 0.0,
        };

        // Two frames: the first lays the content out, the second at the size it asked for.
        let available = (f64::from(area.height) / desktop_scale(scale)) as f32;
        let mut commands = Vec::new();
        for _ in 0..2 {
            if let Some(wanted) = win.paint(&self.shared, &mut commands) {
                win.fit(wanted, available);
            }
        }

        let window = win.host.window();
        let outer = window.outer_size();
        let unit = window.scale_factor() / desktop_scale(window.scale_factor());
        let size = (
            (f64::from(outer.width) / unit) as i32,
            (f64::from(outer.height) / unit) as i32,
        );
        let margin = (f64::from(CORNER_MARGIN) * desktop_scale(scale)) as i32;
        let (x, y) = placed(place, area, pointer, size, margin);
        window.set_outer_position(desktop_position(x, y));
        window.set_visible(true);
        win.shown = true;
        win.paint(&self.shared, &mut commands);
        if place != Place::Corner {
            win.host.window().focus_window();
        }

        let id = win.host.id();
        self.windows.insert(id, win);
        // Asked while being measured, such as the model lists of the settings.
        for command in commands {
            self.execute(event_loop, id, command);
        }
        Some(id)
    }

    /// Opens a borderless window covering one screen.
    pub(super) fn open_overlay(
        &mut self,
        event_loop: &ActiveEventLoop,
        index: usize,
        screen: &Screen,
    ) -> Option<WindowId> {
        let graphics = self.graphics.as_ref()?;
        let role = Role::Overlay(Box::new(Overlay {
            screen: index,
            texture: None,
        }));
        let bounds = screen.bounds;
        let attributes = role
            .attributes(&self.shared)
            .with_position(desktop_position(bounds.x, bounds.y))
            .with_inner_size(desktop_size(bounds.width, bounds.height));
        let host = match Host::new(event_loop, graphics, attributes) {
            Ok(host) => host,
            Err(error) => {
                log::error!("the region selector could not be opened: {error}");
                return None;
            }
        };
        let mut win = Win {
            host,
            role,
            shown: false,
            was_focused: false,
            expires: None,
            height: 0.0,
        };
        if let Role::Overlay(overlay) = &mut win.role {
            let size = [screen.shot.width() as usize, screen.shot.height() as usize];
            // A screenshot is opaque, so its colours need no multiplying by alpha:
            // that takes a noticeable time for millions of pixels.
            let picture = egui::ColorImage::from_rgba_premultiplied(size, screen.shot.as_raw());
            overlay.texture = Some(win.host.egui.load_texture(
                "screen",
                picture,
                egui::TextureOptions::LINEAR,
            ));
        }
        let window = win.host.window();
        // The picture of the screen has to appear and vanish at once: animated, the
        // whole screen seems to jolt.
        #[cfg(windows)]
        platform::without_animation(window);
        window.set_outer_position(desktop_position(bounds.x, bounds.y));
        let _ = window.request_inner_size(desktop_size(bounds.width, bounds.height));
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::WindowExtMacOS as _;
            window.set_simple_fullscreen(true);
        }
        window.set_cursor(winit::window::CursorIcon::Crosshair);
        let id = win.host.id();
        self.windows.insert(id, win);
        Some(id)
    }

    /// Draws a window and carries out what its content asked for.
    pub(super) fn draw(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        if self.draw_overlay(id) {
            return;
        }
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        let mut commands = Vec::new();
        let wanted = win.paint(&self.shared, &mut commands);
        if let Some(wanted) = wanted {
            let available = win
                .host
                .window()
                .current_monitor()
                .map_or(800.0, |monitor| {
                    monitor
                        .size()
                        .to_logical::<f32>(monitor.scale_factor())
                        .height
                });
            let before = win.host.window().outer_size();
            win.fit(wanted, available);
            if matches!(win.role, Role::Response(_)) && win.host.window().outer_size() != before {
                win.keep_on_screen(event_loop);
            }
        }
        for command in commands {
            self.execute(event_loop, id, command);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 1000,
        height: 800,
    };

    #[test]
    fn a_menu_opens_at_the_pointer_and_flips_at_the_edges() {
        let at = |pointer| placed(Place::Pointer, AREA, pointer, (200, 100), 16);
        assert_eq!(at((10, 20)), (10, 20));
        assert_eq!(at((950, 790)), (750, 690));
        assert_eq!(at((-50, -50)), (0, 0));
    }

    #[test]
    fn a_grown_window_is_moved_up_but_not_off_the_top() {
        assert_eq!(lifted(100, 200, AREA), 100);
        assert_eq!(lifted(700, 200, AREA), 600);
        assert_eq!(lifted(700, 2000, AREA), 0);
    }

    #[test]
    fn centres_and_corners() {
        assert_eq!(
            placed(Place::Centre, AREA, (0, 0), (200, 100), 16),
            (400, 350)
        );
        assert_eq!(
            placed(Place::Corner, AREA, (0, 0), (200, 100), 16),
            (784, 684)
        );
        assert_eq!(placed(Place::Centre, AREA, (0, 0), (2000, 900), 16), (0, 0));
    }
}
