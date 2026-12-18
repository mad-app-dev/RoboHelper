//! Choosing a region of the screen: every screen is photographed, then covered with its
//! dimmed picture, on which a rectangle is dragged or marked with two clicks.

use egui::{Color32, Pos2, Stroke};
use robo_core::region::{self, Rect, Screen};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::WindowId;

use super::windows::Role;
use super::{App, Flow};
use crate::platform;

const VEIL: u8 = 96;

pub(super) struct Selector {
    screens: Vec<Screen>,
    overlays: Vec<WindowId>,
    /// The first corner, once chosen.
    anchor: Option<(i32, i32)>,
}

impl App {
    pub(super) fn image_hotkey(&mut self, event_loop: &ActiveEventLoop) {
        if self.selector.is_some() {
            self.close_selector();
        } else if self.flow.window().is_some() {
            self.end_flow();
        } else if matches!(self.flow, Flow::Idle) {
            self.select_region(event_loop);
        }
    }

    fn select_region(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_os = "linux")]
        if !self.capabilities.screen_capture {
            self.portal_region();
            return;
        }
        let screens = match platform::screens() {
            Ok(screens) if !screens.is_empty() => screens,
            Ok(_) => return,
            Err(error) => {
                log::error!("the screen could not be captured: {error}");
                self.notify(event_loop, self.shared.tr("error.capture"));
                return;
            }
        };
        let overlays: Vec<WindowId> = screens
            .iter()
            .enumerate()
            .filter_map(|(index, screen)| self.open_overlay(event_loop, index, screen))
            .collect();
        self.selector = Some(Selector {
            screens,
            overlays,
            anchor: None,
        });
        let pointer = platform::pointer();
        // Drawn before being shown, so that no empty window flashes; the one under the
        // pointer last, so that it has the focus.
        let order = self.selector.as_ref().map(|selector| {
            let mut order: Vec<(WindowId, bool)> = selector
                .overlays
                .iter()
                .zip(&selector.screens)
                .map(|(id, screen)| (*id, screen.bounds.contains(pointer)))
                .collect();
            order.sort_by_key(|(_, under)| *under);
            order
        });
        for (id, under) in order.unwrap_or_default() {
            self.draw_overlay(id);
            if let Some(win) = self.windows.get_mut(&id) {
                win.host.window().set_visible(true);
                win.shown = true;
                if under {
                    win.host.window().focus_window();
                }
            }
            self.draw_overlay(id);
        }
    }

    /// Under Wayland the desktop's own tool chooses the region.
    #[cfg(target_os = "linux")]
    fn portal_region(&mut self) {
        let events = self.proxy.clone();
        self.flow = Flow::Capturing;
        self.runtime.spawn(async move {
            let picture = platform::portal_capture().await;
            let _ = events.send_event(super::AppEvent::Picture(picture));
        });
    }

    #[cfg(target_os = "linux")]
    pub(super) fn portal_answered(
        &mut self,
        event_loop: &ActiveEventLoop,
        picture: Option<Vec<u8>>,
    ) {
        if !matches!(self.flow, Flow::Capturing) {
            return;
        }
        self.flow = Flow::Idle;
        if let Some(png) = picture {
            self.open_mini(event_loop, super::Source::Image(png));
        }
    }

    fn close_selector(&mut self) -> Option<Selector> {
        let selector = self.selector.take()?;
        for id in &selector.overlays {
            self.windows.remove(id);
        }
        Some(selector)
    }

    fn finish_region(&mut self, event_loop: &ActiveEventLoop, from: (i32, i32)) {
        let region = Rect::between(from, platform::pointer());
        let Some(selector) = self.close_selector() else {
            return;
        };
        if region.worth_sending() && matches!(self.flow, Flow::Idle) {
            self.open_region(event_loop, &selector.screens, region);
        }
    }

    /// Handles the events of the overlays; `false` for other windows.
    pub(super) fn selector_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: WindowId,
        event: &WindowEvent,
    ) -> bool {
        let Some(selector) = self.selector.as_mut() else {
            return false;
        };
        if !selector.overlays.contains(&id) {
            return false;
        }
        match event {
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let pointer = platform::pointer();
                match (*state, selector.anchor) {
                    (ElementState::Pressed, None) => selector.anchor = Some(pointer),
                    // The second of two clicks.
                    (ElementState::Pressed, Some(from)) => self.finish_region(event_loop, from),
                    (ElementState::Released, Some(from)) if region::is_drag(from, pointer) => {
                        self.finish_region(event_loop, from);
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            }
            | WindowEvent::CloseRequested => {
                self.close_selector();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                self.close_selector();
            }
            WindowEvent::CursorMoved { .. } => {
                for overlay in &selector.overlays {
                    if let Some(win) = self.windows.get(overlay) {
                        win.host.window().request_redraw();
                    }
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(win) = self.windows.get_mut(&id) {
                    win.host.resize(size.width, size.height);
                    win.host.window().request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                self.draw_overlay(id);
            }
            _ => {}
        }
        true
    }

    /// Draws an overlay; `false` when the window is not one.
    pub(super) fn draw_overlay(&mut self, id: WindowId) -> bool {
        let (Some(selector), Some(win)) = (self.selector.as_ref(), self.windows.get_mut(&id))
        else {
            return false;
        };
        let Role::Overlay(overlay) = &win.role else {
            return false;
        };
        let (Some(screen), Some(texture)) = (
            selector.screens.get(overlay.screen),
            overlay.texture.clone(),
        ) else {
            return false;
        };
        let bounds = screen.bounds;
        let chosen = selector
            .anchor
            .map(|anchor| Rect::between(anchor, platform::pointer()))
            .and_then(|region| region.intersection(&bounds));
        let accent = self.shared.look.accent();
        win.host.render(|ui| {
            let whole = ui.ctx().content_rect();
            let painter = ui.painter();
            let full_uv = egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(texture.id(), whole, full_uv, Color32::WHITE);
            painter.rect_filled(whole, 0.0, Color32::from_black_alpha(VEIL));
            let Some(chosen) = chosen else {
                return;
            };
            // From the desktop to this window: both as fractions of the screen.
            let share = |x: i32, y: i32| {
                Pos2::new(
                    (x - bounds.x) as f32 / bounds.width.max(1) as f32,
                    (y - bounds.y) as f32 / bounds.height.max(1) as f32,
                )
            };
            let uv = egui::Rect::from_min_max(
                share(chosen.x, chosen.y),
                share(chosen.right(), chosen.bottom()),
            );
            let at = |share: Pos2| {
                whole.min + egui::vec2(share.x * whole.width(), share.y * whole.height())
            };
            let rect = egui::Rect::from_min_max(at(uv.min), at(uv.max));
            painter.image(texture.id(), rect, uv, Color32::WHITE);
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(2.0, accent),
                egui::StrokeKind::Outside,
            );
        });
        true
    }
}
