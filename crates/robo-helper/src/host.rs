//! Native windows with an OpenGL context and an egui context each.

use std::error::Error;
use std::ffi::CString;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_glow::glow::{self, HasContext};
use glutin::config::{Config, ConfigTemplateBuilder};
use glutin::context::{ContextAttributesBuilder, PossiblyCurrentContext};
use glutin::display::GetGlDisplay;
use glutin::prelude::*;
use glutin::surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use raw_window_handle::HasWindowHandle;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowId};

/// The OpenGL configuration every window shares.
pub struct Graphics {
    config: Config,
    /// The display was created for this window, which therefore stays for the whole run.
    _anchor: Option<Window>,
}

impl Graphics {
    pub fn new(event_loop: &ActiveEventLoop) -> Result<Self, Box<dyn Error>> {
        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(8)
            .prefer_hardware_accelerated(None);
        let anchor = Window::default_attributes().with_visible(false);
        let (anchor, config) = DisplayBuilder::new()
            .with_window_attributes(Some(anchor))
            .build(event_loop, template, |configs| {
                // Text is anti-aliased by egui itself, so no multisampling.
                configs
                    .reduce(|best, config| {
                        if config.num_samples() < best.num_samples() {
                            config
                        } else {
                            best
                        }
                    })
                    // The builder only calls this with at least one configuration.
                    .unwrap_or_else(|| unreachable!("no OpenGL configuration"))
            })?;
        Ok(Self {
            config,
            _anchor: anchor,
        })
    }
}

/// The fields are dropped in this order: the surface and the context go while the window
/// they belong to still exists.
pub struct Host {
    painter: egui_glow::Painter,
    gl: Arc<glow::Context>,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: Window,
    pub egui: egui::Context,
    state: egui_winit::State,
    /// Events the application itself wants the next frame to see.
    pub pending: Vec<egui::Event>,
    pub repaint_at: Option<Instant>,
    pub painted_at: Instant,
}

impl Host {
    pub fn new(
        event_loop: &ActiveEventLoop,
        graphics: &Graphics,
        attributes: WindowAttributes,
    ) -> Result<Self, Box<dyn Error>> {
        let config = &graphics.config;
        let window = glutin_winit::finalize_window(event_loop, attributes, config)?;
        let raw = window.window_handle()?.as_raw();
        let display = config.display();
        let context_attributes = ContextAttributesBuilder::new().build(Some(raw));
        // SAFETY: the window handle is valid for as long as the window, which outlives
        // the context and the surface (see the field order).
        let context = unsafe { display.create_context(config, &context_attributes)? };
        let surface_attributes =
            window.build_surface_attributes(SurfaceAttributesBuilder::default())?;
        // SAFETY: as above.
        let surface = unsafe { display.create_window_surface(config, &surface_attributes)? };
        let context = context.make_current(&surface)?;
        // Several windows paint from one thread: waiting for vertical sync in each would
        // add up.
        let _ = surface.set_swap_interval(&context, SwapInterval::DontWait);
        // SAFETY: the loader resolves symbols of the context that is now current.
        let gl = Arc::new(unsafe {
            glow::Context::from_loader_function(|name| match CString::new(name) {
                Ok(name) => display.get_proc_address(&name).cast(),
                Err(_) => std::ptr::null(),
            })
        });
        let painter = egui_glow::Painter::new(gl.clone(), "", None, true)?;
        let egui = egui::Context::default();
        // Textures are loaded before the first frame, which is when egui would otherwise
        // learn that a picture of a whole screen fits.
        let max_texture_side = painter.max_texture_side();
        egui.input_mut(|input| input.max_texture_side = max_texture_side);
        let state = egui_winit::State::new(
            egui.clone(),
            egui::ViewportId::ROOT,
            event_loop,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(max_texture_side),
        );
        Ok(Self {
            window,
            surface,
            context,
            painter,
            gl,
            egui,
            state,
            pending: Vec::new(),
            repaint_at: None,
            painted_at: Instant::now(),
        })
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Passes a window event to egui; `true` when a repaint is due.
    pub fn on_event(&mut self, event: &winit::event::WindowEvent) -> bool {
        self.state.on_window_event(&self.window, event).repaint
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let (Some(width), Some(height)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return;
        };
        if self.context.make_current(&self.surface).is_ok() {
            self.surface.resize(&self.context, width, height);
        }
    }

    /// Runs one frame of the interface and draws it.
    pub fn render(&mut self, build: impl FnMut(&mut egui::Ui)) {
        if let Err(error) = self.context.make_current(&self.surface) {
            log::error!("a window could not be drawn: {error}");
            return;
        }
        let mut input = self.state.take_egui_input(&self.window);
        input.events.append(&mut self.pending);
        let mut output = self.egui.run_ui(input, build);
        self.state
            .handle_platform_output(&self.window, output.platform_output);

        let delay = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(Duration::MAX, |viewport| viewport.repaint_delay);
        self.repaint_at = Instant::now().checked_add(delay);
        if delay.is_zero() {
            self.window.request_redraw();
        }

        for (id, deltas) in std::mem::take(&mut output.textures_delta.set) {
            for delta in deltas {
                self.painter.set_texture(id, &delta);
            }
        }
        let primitives = self.egui.tessellate(output.shapes, output.pixels_per_point);
        let size: [u32; 2] = self.window.inner_size().into();
        // SAFETY: the context of this window is current.
        unsafe {
            self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
        }
        self.painter
            .paint_primitives(size, output.pixels_per_point, &primitives);
        for id in std::mem::take(&mut output.textures_delta.free) {
            self.painter.free_texture(id);
        }
        if let Err(error) = self.surface.swap_buffers(&self.context) {
            log::error!("a frame could not be shown: {error}");
        }
        self.painted_at = Instant::now();
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if self.context.make_current(&self.surface).is_ok() {
            self.painter.destroy();
        }
    }
}
