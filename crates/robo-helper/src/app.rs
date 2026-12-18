//! The application: which windows are open, what the current request is doing, and what
//! happens when something is pressed.

mod selector;
mod windows;

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use ai_bridge::{
    AiClient, ChatRequest, Connection, Image, ModelInfo, ProviderKind, Service, ServiceBook,
    StreamEvent,
};
use robo_core::buttons::{self, ActionButton, ButtonKind};
use robo_core::config;
use robo_core::input::{Action, Config};
use robo_core::region::Rect;
use robo_core::settings::Settings;
use robo_core::storage::{self, Storage};
use tokio::runtime::Runtime;
use tokio::task::AbortHandle;
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::WindowId;

use crate::host::Graphics;
use crate::monitor::Monitor;
use crate::platform::{self, Capabilities, RemoteCommand};
use crate::tray::{Tray, TrayCommand};
use crate::ui::buttons::ButtonsView;
use crate::ui::popups::{AddText, Loading, Message, Mini, Notification};
use crate::ui::response::Response;
use crate::ui::services::Services;
use crate::ui::settings::SettingsView;
use crate::ui::{failure_text, Command, Shared, TestOutcome};
use crate::worker::{self, Captured, Job};
use selector::Selector;
use windows::{Role, Win};

const NOTIFICATION_TIME: Duration = Duration::from_secs(5);
/// The shortest interval between two redraws of an answer that is still arriving.
const STREAM_REDRAW: Duration = Duration::from_millis(120);

pub enum AppEvent {
    Action(Action),
    Captured(Captured),
    Stream(u64, StreamEvent),
    Finished(u64, Result<String, ai_bridge::Error>),
    Models(ProviderKind, Option<Vec<ModelInfo>>),
    Tested(Box<TestOutcome>),
    Tray(TrayCommand),
    Remote(RemoteCommand),
    /// The region chosen with the desktop's screenshot tool.
    #[cfg(target_os = "linux")]
    Picture(Option<Vec<u8>>),
}

/// What an answer is asked about.
enum Source {
    Text {
        selection: String,
        /// The window it was selected in.
        target: u64,
    },
    Image(Vec<u8>),
}

impl Source {
    fn kind(&self) -> ButtonKind {
        match self {
            Source::Text { .. } => ButtonKind::Text,
            Source::Image(_) => ButtonKind::Image,
        }
    }
}

struct Request {
    id: u64,
    task: AbortHandle,
}

/// The one request being put together or answered. There is never more than one.
#[derive(Default)]
enum Flow {
    #[default]
    Idle,
    /// The selection is being read.
    Capturing,
    Choosing {
        source: Source,
        window: WindowId,
    },
    Asking {
        source: Source,
        button: Box<ActionButton>,
        window: WindowId,
    },
    Waiting {
        source: Source,
        request: Request,
        window: WindowId,
    },
    Answering {
        source: Source,
        /// `None` once the answer is complete.
        request: Option<Request>,
        window: WindowId,
    },
}

impl Flow {
    fn window(&self) -> Option<WindowId> {
        match self {
            Flow::Idle | Flow::Capturing => None,
            Flow::Choosing { window, .. }
            | Flow::Asking { window, .. }
            | Flow::Waiting { window, .. }
            | Flow::Answering { window, .. } => Some(*window),
        }
    }
}

pub struct App {
    shared: Shared,
    storage: Storage,
    buttons: Vec<ActionButton>,
    image_buttons: Vec<ActionButton>,
    services: ServiceBook,
    capabilities: Capabilities,

    proxy: EventLoopProxy<AppEvent>,
    runtime: Runtime,
    client: AiClient,
    jobs: Sender<Job>,
    monitor: Monitor,

    graphics: Option<Graphics>,
    windows: HashMap<WindowId, Win>,
    tray: Option<Tray>,
    flow: Flow,
    selector: Option<Selector>,
    last_request: u64,
    started: bool,
}

impl App {
    pub fn new(storage: Storage, proxy: EventLoopProxy<AppEvent>, runtime: Runtime) -> Self {
        let settings = Settings::from_json(&storage.read(storage::SETTINGS).unwrap_or_default());
        let shared = Shared::new(settings);
        let load = |kind: ButtonKind, file| kind.load(storage.read(file).as_deref(), &shared.i18n);
        let buttons = load(ButtonKind::Text, storage::BUTTONS);
        let image_buttons = load(ButtonKind::Image, storage::IMAGE_BUTTONS);
        let services = ServiceBook::from_json(&storage.read(storage::SERVICES).unwrap_or_default());

        let captured = proxy.clone();
        let jobs = worker::start(move |result| {
            let _ = captured.send_event(AppEvent::Captured(result));
        });

        Self {
            shared,
            storage,
            buttons,
            image_buttons,
            services,
            capabilities: platform::capabilities(),
            proxy,
            runtime,
            client: AiClient::new(),
            jobs,
            monitor: Monitor::default(),
            graphics: None,
            windows: HashMap::new(),
            tray: None,
            flow: Flow::Idle,
            selector: None,
            last_request: 0,
            started: false,
        }
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) {
        match Graphics::new(event_loop) {
            Ok(graphics) => self.graphics = Some(graphics),
            Err(error) => {
                log::error!("OpenGL is not available: {error}");
                rfd::MessageDialog::new()
                    .set_title(self.shared.tr("error.title"))
                    .set_description(error.to_string())
                    .show();
                event_loop.exit();
                return;
            }
        }

        // Written at once, so that the files exist for whoever looks for them. A file that
        // is there is left alone until something is saved: it may have been edited by
        // hand, with a mistake its owner wants to correct.
        let first_run = !self.storage.exists(storage::SETTINGS);
        if first_run {
            self.save_settings();
        }
        for (kind, file) in [
            (ButtonKind::Text, storage::BUTTONS),
            (ButtonKind::Image, storage::IMAGE_BUTTONS),
        ] {
            if !self.storage.exists(file) {
                self.save_buttons(kind);
            }
        }
        if !self.storage.exists(storage::SERVICES) {
            self.save_services();
        }
        refresh_autostart();
        self.configure_monitor();

        let tray_events = self.proxy.clone();
        let report = move |command| {
            let _ = tray_events.send_event(AppEvent::Tray(command));
        };
        match Tray::new(&self.shared, self.runtime.handle(), report) {
            Ok(tray) => self.tray = Some(tray),
            Err(error) => {
                log::error!("no tray icon: {error}");
                rfd::MessageDialog::new()
                    .set_title(self.shared.tr("error.title"))
                    .set_description(self.shared.tr("error.trayUnsupported"))
                    .show();
                event_loop.exit();
                return;
            }
        }

        if self.capabilities.global_input {
            let actions = self.proxy.clone();
            let started = self.monitor.start(move |action| {
                let _ = actions.send_event(AppEvent::Action(action));
            });
            if let Err(error) = started {
                log::error!("the global hook failed: {error}");
                let key = if cfg!(target_os = "macos") {
                    "error.macPermissions"
                } else {
                    "error.hookFailed"
                };
                self.notify(event_loop, self.shared.tr(key));
            }
        } else if first_run {
            self.notify(event_loop, self.shared.tr("wayland.notice"));
        }
    }

    fn configure_monitor(&self) {
        let settings = &self.shared.settings;
        let mut monitor = self.monitor.lock();
        monitor.config = Config {
            text: settings.hotkey(),
            image: settings.image_hotkey(),
            held: settings.held_hotkey(),
            lasso: settings.lasso_enabled && self.capabilities.screen_capture,
            record: monitor.config.record,
        };
    }

    fn write(&self, file: &str, contents: &str) {
        if let Err(error) = self.storage.write(file, contents) {
            log::error!("{file} could not be saved: {error}");
        }
    }

    fn save_settings(&self) {
        self.write(storage::SETTINGS, &self.shared.settings.to_json());
    }

    fn save_services(&self) {
        self.write(storage::SERVICES, &self.services.to_json());
    }

    fn buttons_of(&mut self, kind: ButtonKind) -> &mut Vec<ActionButton> {
        match kind {
            ButtonKind::Text => &mut self.buttons,
            ButtonKind::Image => &mut self.image_buttons,
        }
    }

    fn save_buttons(&mut self, kind: ButtonKind) {
        let json = buttons::to_json(self.buttons_of(kind));
        let file = match kind {
            ButtonKind::Text => storage::BUTTONS,
            ButtonKind::Image => storage::IMAGE_BUTTONS,
        };
        self.write(file, &json);
    }

    // ---- what starts a request ----------------------------------------------------

    fn act(&mut self, event_loop: &ActiveEventLoop, action: Action) {
        match action {
            Action::TextHotkey => self.text_hotkey(),
            Action::ImageHotkey => self.image_hotkey(event_loop),
            Action::Selection => {
                if matches!(self.flow, Flow::Idle)
                    && self.selector.is_none()
                    && !self.own_window_in_front()
                {
                    self.capture(true, false);
                }
            }
            Action::Circled(region) => self.circled(event_loop, region),
            Action::Pressed(x, y) => self.pressed(x, y),
            Action::Recorded(hotkey) => self.recorded(Some(hotkey)),
            Action::RecordingCancelled => self.recorded(None),
        }
    }

    fn recorded(&mut self, hotkey: Option<robo_core::hotkey::Hotkey>) {
        for win in self.windows.values_mut() {
            if let Role::Settings(view) = &mut win.role {
                view.recorded(hotkey);
                win.host.window().request_redraw();
            }
        }
    }

    fn text_hotkey(&mut self) {
        if self.flow.window().is_some() {
            self.end_flow();
        } else if matches!(self.flow, Flow::Idle) && self.selector.is_none() {
            self.capture(false, true);
        }
    }

    fn capture(&mut self, held: bool, announce_empty: bool) {
        self.flow = Flow::Capturing;
        let job = Job::Capture {
            held,
            announce_empty,
        };
        if self.jobs.send(job).is_err() {
            self.flow = Flow::Idle;
        }
    }

    fn captured(&mut self, event_loop: &ActiveEventLoop, captured: Captured) {
        if !matches!(self.flow, Flow::Capturing) {
            return;
        }
        self.flow = Flow::Idle;
        if captured.text.trim().is_empty() {
            if captured.announce_empty {
                self.notify(event_loop, self.shared.tr("mini.noText"));
            }
            return;
        }
        let source = Source::Text {
            selection: captured.text,
            target: captured.target,
        };
        self.open_mini(event_loop, source);
    }

    fn open_mini(&mut self, event_loop: &ActiveEventLoop, source: Source) {
        let buttons = self.buttons_of(source.kind()).clone();
        if buttons.is_empty() {
            return;
        }
        if let Some(window) = self.open(event_loop, Role::Mini(Mini { buttons })) {
            self.flow = Flow::Choosing { source, window };
        }
    }

    /// The pointer drew around something: the same as selecting that region.
    fn circled(&mut self, event_loop: &ActiveEventLoop, region: Rect) {
        if !matches!(self.flow, Flow::Idle)
            || self.selector.is_some()
            || !self.capabilities.screen_capture
            || self.own_window_in_front()
            || platform::fullscreen_game()
        {
            return;
        }
        // Photographed before anything of ours appears on the screen.
        match platform::screens() {
            Ok(screens) => self.open_region(event_loop, &screens, region),
            Err(error) => {
                log::error!("the screen could not be captured: {error}");
                self.notify(event_loop, self.shared.tr("error.capture"));
            }
        }
    }

    fn open_region(
        &mut self,
        event_loop: &ActiveEventLoop,
        screens: &[robo_core::region::Screen],
        region: Rect,
    ) {
        let png = robo_core::region::crop(screens, region)
            .map(|image| robo_core::region::encode_png(&image));
        match png {
            Some(Ok(png)) => self.open_mini(event_loop, Source::Image(png)),
            Some(Err(error)) => log::error!("the picture could not be encoded: {error}"),
            None => {}
        }
    }

    /// Whether the user is working in one of the application's windows.
    fn own_window_in_front(&self) -> bool {
        self.windows
            .values()
            .any(|win| win.host.window().has_focus())
    }

    /// A button went down somewhere: a menu is dismissed by a click outside it.
    fn pressed(&mut self, x: i32, y: i32) {
        let Flow::Choosing { window, .. } = self.flow else {
            return;
        };
        let outside = self
            .windows
            .get(&window)
            .is_some_and(|win| win.shown && !win.contains((x, y)));
        if outside {
            self.end_flow();
        }
    }

    // ---- the request ---------------------------------------------------------------

    /// Abandons whatever the current request is doing.
    fn end_flow(&mut self) {
        let flow = std::mem::take(&mut self.flow);
        if let Some(window) = flow.window() {
            self.windows.remove(&window);
        }
        match flow {
            Flow::Waiting { request, .. }
            | Flow::Answering {
                request: Some(request),
                ..
            } => request.task.abort(),
            _ => {}
        }
    }

    fn choose(&mut self, event_loop: &ActiveEventLoop, index: usize) {
        match std::mem::take(&mut self.flow) {
            Flow::Choosing { source, window } => {
                self.windows.remove(&window);
                let Some(button) = self.buttons_of(source.kind()).get(index).cloned() else {
                    return;
                };
                if button.ask_extra_text {
                    let view = Role::AddText(AddText {
                        text: String::new(),
                    });
                    if let Some(window) = self.open(event_loop, view) {
                        self.flow = Flow::Asking {
                            source,
                            button: Box::new(button),
                            window,
                        };
                    }
                } else {
                    self.run(event_loop, source, &button, "");
                }
            }
            other => self.flow = other,
        }
    }

    fn send_extra(&mut self, event_loop: &ActiveEventLoop, extra: &str) {
        match std::mem::take(&mut self.flow) {
            Flow::Asking {
                source,
                button,
                window,
            } => {
                self.windows.remove(&window);
                self.run(event_loop, source, &button, extra);
            }
            other => self.flow = other,
        }
    }

    fn run(
        &mut self,
        event_loop: &ActiveEventLoop,
        source: Source,
        button: &ActionButton,
        extra: &str,
    ) {
        let settings = &self.shared.settings;
        let (type_id, selection) = match &source {
            Source::Text { selection, .. } => (&settings.service_type, selection.as_str()),
            Source::Image(_) => (&settings.image_service_type, ""),
        };
        let service = self.services.get(ProviderKind::by_id(type_id)).clone();
        let prompt = buttons::render(&button.prompt, selection, extra, settings.language());
        let model = match &source {
            Source::Text { .. } => service.model.clone(),
            Source::Image(_) => service.image_model.clone(),
        };
        let mut request = ChatRequest::user(model, prompt).with_reasoning(button.reasoning_level);
        if let Source::Image(png) = &source {
            request = request.with_image(Image::png(png.clone()));
        }

        let Some(window) = self.open(event_loop, Role::Loading(Loading::default())) else {
            return;
        };
        self.last_request += 1;
        let id = self.last_request;
        let key = platform::reveal(service.kind().id(), &service.api_key);
        let proxy = self.shared.settings.proxy_for(service.proxy_enabled);
        let client = self.client.clone();
        let events = self.proxy.clone();
        let task = self
            .runtime
            .spawn(async move {
                let connection = Connection::new(&service)
                    .with_key(&key)
                    .with_proxy(proxy.as_ref());
                let stream = events.clone();
                let result = client
                    .chat(&connection, &request, move |event| {
                        let _ = stream.send_event(AppEvent::Stream(id, event));
                    })
                    .await;
                let _ = events.send_event(AppEvent::Finished(id, result));
            })
            .abort_handle();
        self.flow = Flow::Waiting {
            source,
            request: Request { id, task },
            window,
        };
    }

    fn stream(&mut self, event_loop: &ActiveEventLoop, id: u64, event: StreamEvent) {
        match &self.flow {
            Flow::Waiting {
                request, window, ..
            } if request.id == id => match event {
                StreamEvent::Thinking => {
                    if let Some(win) = self.windows.get_mut(window) {
                        if let Role::Loading(view) = &mut win.role {
                            view.thinking = true;
                            win.host.window().request_redraw();
                        }
                    }
                }
                StreamEvent::Chunk(text) => self.open_answer(event_loop, text, true),
                _ => {}
            },
            Flow::Answering {
                request: Some(request),
                window,
                ..
            } if request.id == id => {
                let StreamEvent::Chunk(text) = event else {
                    return;
                };
                if let Some(win) = self.windows.get_mut(window) {
                    if let Role::Response(view) = &mut win.role {
                        view.answer.push_str(&text);
                        win.redraw_after(STREAM_REDRAW);
                    }
                }
            }
            _ => {}
        }
    }

    /// Replaces the progress window with the answer window.
    fn open_answer(&mut self, event_loop: &ActiveEventLoop, text: String, streaming: bool) {
        let (source, request, loading) = match std::mem::take(&mut self.flow) {
            Flow::Waiting {
                source,
                request,
                window,
            } => (source, request, window),
            other => {
                self.flow = other;
                return;
            }
        };
        self.windows.remove(&loading);
        let has_source = matches!(source, Source::Text { target, .. } if target != 0)
            && self.capabilities.synthetic_input;
        let view = Role::Response(Box::new(Response::new(text, has_source)));
        match self.open(event_loop, view) {
            Some(window) => {
                self.flow = Flow::Answering {
                    source,
                    request: streaming.then_some(request),
                    window,
                };
            }
            None => request.task.abort(),
        }
    }

    fn finished(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: u64,
        result: Result<String, ai_bridge::Error>,
    ) {
        let current = match &self.flow {
            Flow::Waiting { request, .. } => request.id == id,
            Flow::Answering {
                request: Some(request),
                ..
            } => request.id == id,
            _ => false,
        };
        if !current {
            return;
        }
        match result {
            Ok(answer) => match &mut self.flow {
                Flow::Waiting { .. } => self.open_answer(event_loop, answer, false),
                Flow::Answering {
                    request, window, ..
                } => {
                    *request = None;
                    if let Some(win) = self.windows.get_mut(window) {
                        if let Role::Response(view) = &mut win.role {
                            view.answer = answer;
                            win.host.window().request_redraw();
                        }
                    }
                }
                _ => {}
            },
            Err(error) => {
                log::warn!("the request failed: {error}");
                self.end_flow();
                let text = failure_text(&self.shared.i18n, &error);
                self.open(event_loop, Role::Message(Message { text }));
            }
        }
    }

    fn replace_or_drop(&mut self, replacement: Option<String>) {
        let target = match &self.flow {
            Flow::Answering {
                source: Source::Text { target, .. },
                ..
            } => *target,
            _ => return,
        };
        self.end_flow();
        let job = match replacement {
            Some(text) => Job::Insert { text, target },
            None => Job::Deselect { target },
        };
        let _ = self.jobs.send(job);
    }

    // ---- other windows -------------------------------------------------------------

    fn notify(&mut self, event_loop: &ActiveEventLoop, text: String) {
        self.windows
            .retain(|_, win| !matches!(win.role, Role::Notification(_)));
        let view = Role::Notification(Notification { text });
        if let Some(window) = self.open(event_loop, view) {
            if let Some(win) = self.windows.get_mut(&window) {
                win.expires = Some(Instant::now() + NOTIFICATION_TIME);
            }
        }
    }

    /// Brings an open window of this sort to the front.
    fn focus_existing(&mut self, wanted: impl Fn(&Role) -> bool) -> bool {
        match self.windows.values().find(|win| wanted(&win.role)) {
            Some(win) => {
                win.host.window().set_minimized(false);
                win.host.window().focus_window();
                true
            }
            None => false,
        }
    }

    fn open_settings(&mut self, event_loop: &ActiveEventLoop) {
        if self.focus_existing(|role| matches!(role, Role::Settings(_))) {
            return;
        }
        let services = self.services.all().to_vec();
        let view = SettingsView::new(
            self.shared.settings.clone(),
            services,
            platform::autostart_read().is_some(),
            self.capabilities,
        );
        self.open(event_loop, Role::Settings(Box::new(view)));
    }

    fn open_buttons(&mut self, event_loop: &ActiveEventLoop, kind: ButtonKind) {
        if self.focus_existing(|role| matches!(role, Role::Buttons(view) if view.kind == kind)) {
            return;
        }
        let view = ButtonsView::new(kind, self.buttons_of(kind).clone());
        self.open(event_loop, Role::Buttons(Box::new(view)));
    }

    fn open_services(&mut self, event_loop: &ActiveEventLoop) {
        if self.focus_existing(|role| matches!(role, Role::Services(_))) {
            return;
        }
        let mut services = self.services.all().to_vec();
        for service in &mut services {
            service.api_key = platform::reveal(service.kind().id(), &service.api_key);
        }
        let view = Services::new(services, &self.shared.i18n);
        self.open(event_loop, Role::Services(Box::new(view)));
    }

    fn tray_command(&mut self, event_loop: &ActiveEventLoop, command: TrayCommand) {
        match command {
            TrayCommand::ImageButtons => self.open_buttons(event_loop, ButtonKind::Image),
            TrayCommand::Buttons => self.open_buttons(event_loop, ButtonKind::Text),
            TrayCommand::Services => self.open_services(event_loop),
            TrayCommand::Settings => self.open_settings(event_loop),
            TrayCommand::Exit => {
                self.end_flow();
                self.windows.clear();
                self.tray = None;
                event_loop.exit();
            }
        }
    }

    /// Closes a window at the user's request.
    fn close(&mut self, id: WindowId) {
        if self.flow.window() == Some(id) {
            self.end_flow();
            return;
        }
        if let Some(win) = self.windows.remove(&id) {
            if matches!(win.role, Role::Settings(_)) {
                self.monitor.lock().config.record = None;
            }
        }
    }

    // ---- settings ------------------------------------------------------------------

    fn apply_settings(&mut self, settings: Settings) {
        let previous = std::mem::replace(&mut self.shared, Shared::new(settings));
        self.save_settings();
        self.configure_monitor();

        if previous.settings.language != self.shared.settings.language {
            for kind in [ButtonKind::Text, ButtonKind::Image] {
                let i18n = self.shared.i18n.clone();
                buttons::relabel(self.buttons_of(kind), &i18n);
                self.save_buttons(kind);
            }
            self.windows
                .retain(|_, win| !matches!(win.role, Role::Buttons(_) | Role::Services(_)));
        }
        let look = self.shared.look;
        for win in self.windows.values_mut() {
            win.restyle(look, self.shared.settings.tray_icon_color);
        }
        if let Some(tray) = &mut self.tray {
            tray.update(&self.shared);
        }
    }

    fn save_form(
        &mut self,
        event_loop: &ActiveEventLoop,
        settings: Settings,
        changed: Vec<Service>,
        autostart: bool,
    ) {
        for service in changed {
            let stored = self.services.get_mut(service.kind());
            stored.model = service.model;
            stored.image_model = service.image_model;
            stored.models = service.models;
        }
        self.save_services();
        self.apply_settings(settings);
        if autostart != platform::autostart_read().is_some() {
            let command = autostart.then(platform::autostart_command).flatten();
            if let Err(error) = platform::autostart_write(command.as_deref()) {
                log::error!("autostart could not be changed: {error}");
                let text = self.shared.tr("settings.autostart.failed");
                self.open(event_loop, Role::Message(Message { text }));
            }
        }
    }

    fn close_editors(&mut self) {
        self.windows
            .retain(|_, win| !matches!(win.role, Role::Buttons(_) | Role::Services(_)));
    }

    fn reset(&mut self, event_loop: &ActiveEventLoop) {
        self.services = ServiceBook::default();
        self.save_services();
        // The language first: the buttons are named in it.
        self.apply_settings(Settings::default());
        for kind in [ButtonKind::Text, ButtonKind::Image] {
            *self.buttons_of(kind) = kind.defaults(&self.shared.i18n);
            self.save_buttons(kind);
        }
        self.close_editors();
        self.notify(event_loop, self.shared.tr("settings.reset.done"));
    }

    fn import(&mut self, event_loop: &ActiveEventLoop, path: &std::path::Path) {
        let sections = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| config::parse(&text));
        let Some(sections) = sections else {
            let text = self.shared.tr("settings.import.failed");
            self.open(event_loop, Role::Message(Message { text }));
            return;
        };
        let settings = Settings::from_json(&sections.settings.to_string());
        self.services = ServiceBook::from_json(&sections.services.to_string());
        self.save_services();
        self.apply_settings(settings);
        let images = sections.image_buttons.map(|value| value.to_string());
        self.buttons =
            ButtonKind::Text.load(Some(&sections.buttons.to_string()), &self.shared.i18n);
        // A document from before the image buttons leaves them as they are.
        if let Some(images) = images {
            self.image_buttons = ButtonKind::Image.load(Some(&images), &self.shared.i18n);
        }
        self.save_buttons(ButtonKind::Text);
        self.save_buttons(ButtonKind::Image);
        self.close_editors();
        self.notify(event_loop, self.shared.tr("settings.import.done"));
    }

    fn export(&mut self, event_loop: &ActiveEventLoop, path: &std::path::Path) {
        let read = |file| self.storage.read(file);
        let document = config::bundle(
            read(storage::SETTINGS).as_deref(),
            read(storage::BUTTONS).as_deref(),
            read(storage::SERVICES).as_deref(),
            read(storage::IMAGE_BUTTONS).as_deref(),
        );
        match std::fs::write(path, document) {
            Ok(()) => self.notify(event_loop, self.shared.tr("settings.export.done")),
            Err(error) => {
                log::error!("the export failed: {error}");
                let text = self.shared.tr("settings.export.failed");
                self.open(event_loop, Role::Message(Message { text }));
            }
        }
    }

    fn save_service(&mut self, edited: Service) {
        let kind = edited.kind();
        let key = platform::protect(kind.id(), &edited.api_key);
        let stored = self.services.get_mut(kind);
        stored.url = edited.url;
        stored.api_key = key;
        stored.proxy_enabled = edited.proxy_enabled;
        self.save_services();
    }

    fn load_models(&self, service: Service, settings: Settings) {
        let client = self.client.clone();
        let events = self.proxy.clone();
        let key = platform::reveal(service.kind().id(), &service.api_key);
        let proxy = settings.proxy_for(service.proxy_enabled);
        self.runtime.spawn(async move {
            let connection = Connection::new(&service)
                .with_key(&key)
                .with_proxy(proxy.as_ref());
            let models = client
                .list_models(&connection)
                .await
                .map_err(|error| log::warn!("no model list: {error}"))
                .ok();
            let _ = events.send_event(AppEvent::Models(service.kind(), models));
        });
    }

    fn test_model(&self, service: Service, settings: Settings, model: String, images: bool) {
        let client = self.client.clone();
        let events = self.proxy.clone();
        let key = platform::reveal(service.kind().id(), &service.api_key);
        let proxy = settings.proxy_for(service.proxy_enabled);
        self.runtime.spawn(async move {
            let connection = Connection::new(&service)
                .with_key(&key)
                .with_proxy(proxy.as_ref());
            let picture = images.then(Image::probe);
            let result = client.probe(&connection, &model, picture).await;
            let _ = events.send_event(AppEvent::Tested(Box::new(TestOutcome {
                kind: service.kind(),
                model,
                images,
                result,
            })));
        });
    }

    fn execute(&mut self, event_loop: &ActiveEventLoop, from: WindowId, command: Command) {
        match command {
            Command::Close => self.close(from),
            Command::Drag => {
                if let Some(win) = self.windows.get(&from) {
                    if let Err(error) = win.host.window().drag_window() {
                        log::warn!("the window cannot be moved: {error}");
                    }
                }
            }
            Command::Choose(index) => self.choose(event_loop, index),
            Command::SendExtra(text) => self.send_extra(event_loop, &text),
            Command::CopyAnswer(text) => {
                self.end_flow();
                let _ = self.jobs.send(Job::Copy(text));
            }
            Command::Replace(text) => self.replace_or_drop(Some(text)),
            Command::Deselect => self.replace_or_drop(None),
            Command::SaveSettings {
                settings,
                services,
                autostart,
            } => self.save_form(event_loop, *settings, services, autostart),
            Command::Record(slot) => {
                self.monitor.lock().config.record = slot.map(|slot| slot.record());
            }
            Command::Reset => self.reset(event_loop),
            Command::Import(path) => self.import(event_loop, &path),
            Command::Export(path) => self.export(event_loop, &path),
            Command::LoadModels(service, settings) => self.load_models(*service, *settings),
            Command::TestModel {
                service,
                settings,
                model,
                images,
            } => self.test_model(*service, *settings, model, images),
            Command::SaveButtons(kind, buttons) => {
                *self.buttons_of(kind) = buttons;
                self.save_buttons(kind);
            }
            Command::SaveService(service) => self.save_service(*service),
        }
    }

    fn with_settings_view(&mut self, apply: impl Fn(&mut SettingsView, &Shared)) {
        for win in self.windows.values_mut() {
            if let Role::Settings(view) = &mut win.role {
                apply(view, &self.shared);
                win.host.window().request_redraw();
            }
        }
    }
}

/// An entry left from a copy of the program that has since moved is rewritten. It is
/// never created here.
fn refresh_autostart() {
    let (Some(stored), Some(current)) = (platform::autostart_read(), platform::autostart_command())
    else {
        return;
    };
    if stored != current {
        if let Err(error) = platform::autostart_write(Some(&current)) {
            log::warn!("the autostart entry could not be updated: {error}");
        }
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if cause == StartCause::Init && !self.started {
            self.started = true;
            self.start(event_loop);
            return;
        }
        let now = Instant::now();
        let expired: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|(_, win)| win.expires.is_some_and(|at| at <= now))
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            self.windows.remove(&id);
        }
        for win in self.windows.values_mut() {
            if win.host.repaint_at.is_some_and(|at| at <= now) {
                win.host.repaint_at = None;
                win.host.window().request_redraw();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::Action(action) => self.act(event_loop, action),
            AppEvent::Captured(captured) => self.captured(event_loop, captured),
            AppEvent::Stream(id, event) => self.stream(event_loop, id, event),
            AppEvent::Finished(id, result) => self.finished(event_loop, id, result),
            AppEvent::Models(kind, models) => {
                self.with_settings_view(|view, _| view.models_loaded(kind, models.clone()));
            }
            AppEvent::Tested(outcome) => {
                self.with_settings_view(|view, shared| {
                    view.tested(&shared.i18n, (*outcome).clone())
                });
            }
            AppEvent::Tray(command) => self.tray_command(event_loop, command),
            #[cfg(target_os = "linux")]
            AppEvent::Picture(picture) => self.portal_answered(event_loop, picture),
            AppEvent::Remote(command) => match command {
                RemoteCommand::Text => self.text_hotkey(),
                RemoteCommand::Region => self.image_hotkey(event_loop),
                RemoteCommand::Settings => self.open_settings(event_loop),
            },
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.selector_event(event_loop, id, &event) {
            return;
        }
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        let repaint = win.host.on_event(&event);
        match event {
            WindowEvent::CloseRequested => self.close(id),
            WindowEvent::RedrawRequested => self.draw(event_loop, id),
            WindowEvent::Resized(size) => {
                win.host.resize(size.width, size.height);
                win.host.window().request_redraw();
            }
            WindowEvent::Focused(focused) => {
                // A menu goes away when something else takes over.
                let menu = matches!(&self.flow, Flow::Choosing { window, .. } if *window == id);
                if focused {
                    win.was_focused = true;
                } else if menu && win.was_focused {
                    self.end_flow();
                }
            }
            _ => {
                if repaint {
                    win.host.window().request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let next = self
            .windows
            .values()
            .flat_map(|win| [win.host.repaint_at, win.expires])
            .flatten()
            .min();
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
