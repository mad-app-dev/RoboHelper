//! The settings window. It edits a copy: nothing takes effect until saved.

use ai_bridge::{ModelInfo, ProviderKind, ProxyKind, Service};
use egui::epaint::Hsva;
use egui::{Align, CentralPanel, Frame, Key, Layout, Modal, Panel, RichText, Ui, Vec2};
use robo_core::config::DEFAULT_FILE_NAME;
use robo_core::hotkey::Hotkey;
use robo_core::i18n::{I18n, Language};
use robo_core::settings::{MiniButtonStyle, Settings, Theme};

use super::services::{kind_name, sorted_kinds};
use super::{colour, failure_text, widgets, Command, Shared, Slot, TestOutcome};
use crate::platform::Capabilities;
use crate::theme;

const COLUMN_WIDTH: f32 = 480.0;
const COLUMN_GAP: f32 = 16.0;
const MARGIN: i8 = 12;
pub const WIDTH: f32 = COLUMN_WIDTH * 2.0 + COLUMN_GAP + MARGIN as f32 * 2.0;

/// "id (free, streaming, reasoning)".
fn model_label(i18n: &I18n, model: &ModelInfo) -> String {
    let traits: Vec<String> = [
        (model.free, "model.trait.free"),
        (model.streaming, "model.trait.streaming"),
        (model.reasoning, "model.trait.reasoning"),
    ]
    .into_iter()
    .filter(|(has, _)| *has)
    .map(|(_, key)| i18n.get(key))
    .collect();
    if traits.is_empty() {
        model.id.clone()
    } else {
        format!("{} ({})", model.id, traits.join(", "))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Status {
    #[default]
    None,
    Loading,
    Failed,
    Testing,
    TestFailed,
}

/// The choice of a service and its model, for text or for images.
struct Block {
    images: bool,
    kind: ProviderKind,
    model: String,
    status: Status,
}

impl Block {
    fn qualifies(&self, service: &Service, model: &ModelInfo) -> bool {
        if self.images {
            service.offers_model_for_images(model)
        } else {
            service.offers_model_for_text(model)
        }
    }

    /// The models to offer, the chosen one included even when the list lacks it.
    fn offered(&self, service: &Service) -> Vec<ModelInfo> {
        let mut models: Vec<ModelInfo> = service
            .models
            .iter()
            .filter(|model| self.qualifies(service, model))
            .cloned()
            .collect();
        if !self.model.is_empty() && models.iter().all(|m| m.id != self.model) {
            models.insert(0, ModelInfo::plain(self.model.as_str()));
        }
        models
    }

    /// Takes the stored model of the service, or else the first offered one.
    fn adopt(&mut self, service: &Service) {
        self.model = if self.images {
            service.image_model.clone()
        } else {
            service.model.clone()
        };
        if self.model.is_empty() {
            if let Some(first) = self.offered(service).first() {
                self.model = first.id.clone();
            }
        }
    }
}

/// Which colour of the settings is being picked.
#[derive(Clone, Copy)]
enum ColourOf {
    Accent,
    Icon,
}

enum Dialog {
    Colour(ColourOf, Hsva),
    Record(Slot),
    ConfirmReset,
    ConfirmImport(std::path::PathBuf),
    Info { title: String, text: String },
}

pub struct SettingsView {
    draft: Settings,
    services: Vec<Service>,
    /// Kinds whose model list was fetched or tested here.
    refreshed: Vec<ProviderKind>,
    /// Kinds already asked for their list by themselves.
    asked: Vec<ProviderKind>,
    text: Block,
    image: Block,
    port: String,
    autostart: bool,
    capabilities: Capabilities,
    dialog: Option<Dialog>,
}

impl SettingsView {
    pub fn new(
        settings: Settings,
        services: Vec<Service>,
        autostart: bool,
        capabilities: Capabilities,
    ) -> Self {
        let block = |id: &str, images| Block {
            images,
            kind: ProviderKind::by_id(id),
            model: String::new(),
            status: Status::None,
        };
        let text = block(&settings.service_type, false);
        let image = block(&settings.image_service_type, true);
        let port = settings.proxy_port.to_string();
        let mut view = Self {
            draft: settings,
            services,
            refreshed: Vec::new(),
            asked: Vec::new(),
            text,
            image,
            port,
            autostart,
            capabilities,
            dialog: None,
        };
        for images in [false, true] {
            view.adopt(images);
        }
        view
    }

    fn block(&mut self, images: bool) -> &mut Block {
        if images {
            &mut self.image
        } else {
            &mut self.text
        }
    }

    fn service(&self, kind: ProviderKind) -> Service {
        self.services
            .iter()
            .find(|s| s.kind() == kind)
            .cloned()
            .unwrap_or_else(|| Service::new(kind))
    }

    fn adopt(&mut self, images: bool) {
        let kind = self.block(images).kind;
        let service = self.service(kind);
        let block = if images {
            &mut self.image
        } else {
            &mut self.text
        };
        block.status = Status::None;
        block.adopt(&service);
    }

    /// The draft with the form applied, or `None` after telling what is wrong with it.
    fn applied(&mut self, i18n: &I18n) -> Option<Settings> {
        match self.port.trim().parse::<u16>() {
            Ok(port) if port > 0 => self.draft.proxy_port = port.into(),
            _ => {
                self.dialog = Some(Dialog::Info {
                    title: i18n.get("proxy.title"),
                    text: i18n.get("proxy.portInvalid"),
                });
                return None;
            }
        }
        let mut settings = self.draft.clone();
        settings.proxy_host = settings.proxy_host.trim().into();
        settings.service_type = self.text.kind.id().into();
        settings.image_service_type = self.image.kind.id().into();
        Some(settings)
    }

    fn load_models(&mut self, images: bool, i18n: &I18n, out: &mut Vec<Command>) {
        let Some(settings) = self.applied(i18n) else {
            return;
        };
        let kind = self.block(images).kind;
        self.block(images).status = Status::Loading;
        out.push(Command::LoadModels(
            Box::new(self.service(kind)),
            Box::new(settings),
        ));
    }

    /// The list of a service arrived, or did not.
    pub fn models_loaded(&mut self, kind: ProviderKind, models: Option<Vec<ModelInfo>>) {
        let found = models.is_some();
        if let (Some(models), Some(service)) =
            (models, self.services.iter_mut().find(|s| s.kind() == kind))
        {
            service.models = models;
            self.refreshed.push(kind);
        }
        let service = self.service(kind);
        for block in [&mut self.text, &mut self.image] {
            if block.kind != kind {
                continue;
            }
            if block.status == Status::Loading {
                block.status = if found { Status::None } else { Status::Failed };
            }
            if block.model.is_empty() {
                block.adopt(&service);
            }
        }
    }

    pub fn tested(&mut self, i18n: &I18n, outcome: TestOutcome) {
        let TestOutcome {
            kind,
            model,
            images,
            result,
        } = outcome;
        let block = self.block(images);
        if block.kind != kind || block.status != Status::Testing {
            return;
        }
        let title = i18n.get("settings.model.test.title");
        let text = match result {
            Ok(probe) => {
                block.status = Status::None;
                if let Some(service) = self.services.iter_mut().find(|s| s.kind() == kind) {
                    service.record_test(&model, probe.reasoning, probe.streaming, probe.vision);
                    self.refreshed.push(kind);
                }
                let yes = |flag| i18n.get(if flag { "common.yes" } else { "common.no" });
                let key = if probe.vision {
                    "settings.model.test.done.image"
                } else {
                    "settings.model.test.done"
                };
                i18n.format(key, &[&model, &yes(probe.reasoning), &yes(probe.streaming)])
            }
            Err(error) => {
                block.status = Status::TestFailed;
                failure_text(i18n, &error)
            }
        };
        self.dialog = Some(Dialog::Info { title, text });
    }

    /// The shortcut asked for was pressed, or the recording was cancelled.
    pub fn recorded(&mut self, hotkey: Option<Hotkey>) {
        let Some(Dialog::Record(slot)) = self.dialog else {
            return;
        };
        self.dialog = None;
        if let Some(hotkey) = hotkey {
            self.set_slot(slot, hotkey);
        }
    }

    fn set_slot(&mut self, slot: Slot, hotkey: Hotkey) {
        match slot {
            Slot::Text => self.draft.set_hotkey(hotkey),
            Slot::Image => self.draft.set_image_hotkey(hotkey),
            Slot::Held => self.draft.pre_hotkey_modifiers = hotkey.modifiers,
        }
    }

    fn save(&mut self, i18n: &I18n, out: &mut Vec<Command>) {
        let Some(settings) = self.applied(i18n) else {
            return;
        };
        let mut changed = Vec::new();
        for mut service in self.services.clone() {
            let kind = service.kind();
            let mut touched = self.refreshed.contains(&kind);
            if kind == self.text.kind && !self.text.model.is_empty() {
                service.model = self.text.model.clone();
                touched = true;
            }
            if kind == self.image.kind && !self.image.model.is_empty() {
                service.image_model = self.image.model.clone();
                touched = true;
            }
            if touched {
                changed.push(service);
            }
        }
        out.push(Command::SaveSettings {
            settings: Box::new(settings),
            services: changed,
            autostart: self.autostart,
        });
        out.push(Command::Close);
    }

    /// Returns the height the whole form would take.
    pub fn ui(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> f32 {
        // A service that never listed its models is asked once.
        for images in [false, true] {
            let kind = self.block(images).kind;
            if !self.asked.contains(&kind) && !self.service(kind).has_usable_model_list() {
                self.asked.push(kind);
                self.load_models(images, &shared.i18n, out);
            }
        }

        let frame = Frame::central_panel(ui.style()).inner_margin(MARGIN);
        let bottom = Panel::bottom("actions")
            .frame(frame)
            .show_separator_line(false)
            .show(ui, |ui| self.actions(ui, shared, out));
        let bottom_height = bottom.response.rect.height();
        let content = CentralPanel::default().frame(frame).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| self.form(ui, shared, out))
                .content_size
                .y
        });
        self.show_dialog(ui, shared, out);
        content.inner + bottom_height + f32::from(MARGIN) * 2.0
    }

    /// Two columns side by side, so that the window fits on a low screen.
    fn form(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = COLUMN_GAP;
            column(ui, |ui| {
                self.general(ui, shared);
                widgets::group(ui, shared.tr("settings.aiGroup"), |ui| {
                    self.service_block(ui, shared, false, out);
                });
                widgets::group(ui, shared.tr("settings.imageAiGroup"), |ui| {
                    self.service_block(ui, shared, true, out);
                });
            });
            column(ui, |ui| {
                widgets::group(ui, shared.tr("settings.hotkeysGroup"), |ui| {
                    self.hotkeys(ui, shared, out);
                });
                widgets::group(ui, shared.tr("settings.miniButtons"), |ui| {
                    self.mini_buttons(ui, shared);
                });
                widgets::group(ui, shared.tr("proxy.title"), |ui| self.proxy(ui, shared));
            });
        });
    }

    fn general(&mut self, ui: &mut Ui, shared: &Shared) {
        let tr = |key: &str| shared.tr(key);
        let labels = [
            "settings.language",
            "settings.theme",
            "settings.accentColor",
            "settings.appIconColor",
        ]
        .map(tr);
        let width = widgets::label_width(ui, &labels);
        let [language_label, theme_label, accent_label, icon_label] = labels;

        widgets::row(ui, width, &language_label, |ui| {
            let mut language = Language::by_code(&self.draft.language);
            let field = ui.available_width();
            widgets::choose(ui, "language", &mut language, &Language::ALL, field, |l| {
                tr(&format!("language.{}", l.code()))
            });
            self.draft.language = language.code().into();
        });
        widgets::row(ui, width, &theme_label, |ui| {
            let mut chosen = Theme::by_id(&self.draft.theme);
            let field = ui.available_width();
            widgets::choose(ui, "theme", &mut chosen, &Theme::ALL, field, |t| {
                tr(&format!("theme.{}", t.id()))
            });
            self.draft.theme = chosen.id().into();
        });
        for (label, hint, target) in [
            (
                accent_label,
                "settings.accentColor.choose",
                ColourOf::Accent,
            ),
            (icon_label, "settings.appIconColor.choose", ColourOf::Icon),
        ] {
            widgets::row(ui, width, &label, |ui| {
                let value = *self.colour(target);
                let text = format!("#{value:06X}");
                let field = ui.available_width();
                let content = (widgets::swatch(theme::colour(value)), text);
                if widgets::wide_button(ui, field, content)
                    .on_hover_text(tr(hint))
                    .clicked()
                {
                    self.dialog = Some(Dialog::Colour(target, colour::to_hsv(value)));
                }
            });
        }
        widgets::checkbox(ui, &mut self.draft.show_tooltips, tr("settings.tooltips"));
        widgets::checkbox(ui, &mut self.autostart, tr("settings.autostart"));
    }

    fn colour(&mut self, of: ColourOf) -> &mut u32 {
        match of {
            ColourOf::Accent => &mut self.draft.accent_color,
            ColourOf::Icon => &mut self.draft.tray_icon_color,
        }
    }

    fn hotkeys(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        if !self.capabilities.global_input {
            ui.add(egui::Label::new(shared.tr("wayland.notice")).wrap());
            return;
        }
        let labels = [
            "settings.hotkey.after",
            "settings.hotkey.before",
            "settings.hotkey.image",
        ]
        .map(|key| shared.tr(key));
        let width = widgets::label_width(ui, &labels);
        let slots = [
            (Slot::Text, "settings.hotkey.after.hint"),
            (Slot::Held, "settings.hotkey.before.hint"),
            (Slot::Image, "settings.hotkey.image.hint"),
        ];
        for ((slot, hint), label) in slots.into_iter().zip(labels) {
            self.hotkey_row(ui, shared, slot, width, &label, out);
            // The explanation belongs to the row above it.
            ui.add_space(-5.0);
            widgets::hint(ui, &shared.tr(hint));
        }
        widgets::checkbox(
            ui,
            &mut self.draft.lasso_enabled,
            shared.tr("settings.lasso"),
        );
    }

    fn mini_buttons(&mut self, ui: &mut Ui, shared: &Shared) {
        let mut style = self.draft.mini_button_style();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for choice in MiniButtonStyle::ALL {
                let label = shared.tr(&format!("settings.miniButtons.{}", choice.id()));
                widgets::radio(ui, &mut style, choice, label);
            }
        });
        self.draft.mini_button_style = style.id().into();
    }

    fn proxy(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.horizontal(|ui| {
            ui.label(shared.tr("proxy.type"));
            let mut kind = self.draft.proxy_kind();
            let kinds = [ProxyKind::Socks5, ProxyKind::Socks4, ProxyKind::Http];
            widgets::choose(ui, "proxy-type", &mut kind, &kinds, 96.0, |k| {
                shared.tr(&format!("proxy.type.{}", k.id()))
            });
            if kind != self.draft.proxy_kind() {
                self.port = kind.default_port().to_string();
            }
            self.draft.proxy_type = kind.id().into();

            ui.add_space(6.0);
            ui.label(shared.tr("proxy.host"));
            // What the port and its label take is kept free on the right.
            let port = shared.tr("proxy.port");
            let rest = widgets::label_width(ui, std::slice::from_ref(&port)) + 84.0;
            let width = (ui.available_width() - rest).max(60.0);
            ui.add(widgets::field(&mut self.draft.proxy_host).desired_width(width));
            ui.add_space(6.0);
            ui.label(port);
            ui.add(widgets::field(&mut self.port).desired_width(66.0));
        });
    }

    fn service_block(
        &mut self,
        ui: &mut Ui,
        shared: &Shared,
        images: bool,
        out: &mut Vec<Command>,
    ) {
        let id = if images { "image" } else { "text" };
        let kind = self.block(images).kind;
        let service = self.service(kind);
        let offered = self.block(images).offered(&service);
        let labels = [shared.tr("settings.service"), shared.tr("settings.model")];
        let width = widgets::label_width(ui, &labels);
        let [service_label, model_label_text] = labels;

        let mut selected = kind;
        widgets::row(ui, width, &service_label, |ui| {
            let field = ui.available_width();
            widgets::choose(
                ui,
                (id, "service"),
                &mut selected,
                &sorted_kinds(&shared.i18n),
                field,
                |k| kind_name(&shared.i18n, k),
            );
        });

        widgets::row(ui, width, &model_label_text, |ui| {
            let field =
                ui.available_width() - (widgets::ICON_BUTTON + ui.spacing().item_spacing.x) * 2.0;
            let chosen = &mut self.block(images).model;
            let label = offered
                .iter()
                .find(|m| &m.id == chosen)
                .map(|m| model_label(&shared.i18n, m))
                .unwrap_or_default();
            widgets::combo(ui, (id, "model"), label, field, |ui| {
                for model in &offered {
                    let label = model_label(&shared.i18n, model);
                    if widgets::item(ui, *chosen == model.id, &label).clicked() {
                        chosen.clone_from(&model.id);
                    }
                }
            });

            let idle = self.block(images).status != Status::Testing;
            let key = if images {
                "settings.model.test.image"
            } else {
                "settings.model.test"
            };
            let model = self.block(images).model.clone();
            let ready = idle && !model.is_empty();
            if widgets::tool_button(ui, ready, "mdi2c-connection", shared.tr(key)).clicked() {
                if let Some(settings) = self.applied(&shared.i18n) {
                    self.block(images).status = Status::Testing;
                    out.push(Command::TestModel {
                        service: Box::new(self.service(kind)),
                        settings: Box::new(settings),
                        model,
                        images,
                    });
                }
            }
            let reload = shared.tr("settings.model.reload");
            if widgets::tool_button(ui, true, "mdi2r-refresh", reload).clicked() {
                self.load_models(images, &shared.i18n, out);
            }
        });

        if selected != kind {
            self.block(images).kind = selected;
            self.adopt(images);
        }
        let status = match self.block(images).status {
            Status::Loading => shared.tr("settings.model.loading"),
            Status::Failed => shared.tr("settings.model.failed"),
            Status::Testing => shared.tr("settings.model.testing"),
            Status::TestFailed => shared.tr("settings.model.test.failed"),
            Status::None if offered.is_empty() => " ".into(),
            Status::None => shared
                .i18n
                .format("settings.model.loaded", &[&offered.len().to_string()]),
        };
        ui.add_space(-5.0);
        widgets::row(ui, width, "", |ui| widgets::hint(ui, &status));
    }

    fn hotkey_row(
        &mut self,
        ui: &mut Ui,
        shared: &Shared,
        slot: Slot,
        width: f32,
        label: &str,
        out: &mut Vec<Command>,
    ) {
        let hotkey = match slot {
            Slot::Text => self.draft.hotkey(),
            Slot::Image => self.draft.image_hotkey(),
            Slot::Held => self.draft.held_hotkey(),
        };
        widgets::row(ui, width, label, |ui| {
            let described = if hotkey.is_assigned() {
                hotkey.describe()
            } else {
                shared.tr("settings.hotkey.none")
            };
            let field = ui.available_width() - widgets::ICON_BUTTON - ui.spacing().item_spacing.x;
            // As high as the button beside it.
            ui.spacing_mut().interact_size.y = widgets::ICON_BUTTON;
            let response = widgets::wide_button(ui, field, described);
            if response.clicked() {
                // Otherwise Space or Enter being recorded would press the button again.
                response.surrender_focus();
                self.dialog = Some(Dialog::Record(slot));
                out.push(Command::Record(Some(slot)));
            }
            let clear = shared.tr("settings.hotkey.clear");
            if widgets::tool_button(ui, true, "mdi2c-close", clear).clicked() {
                self.set_slot(slot, Hotkey::NONE);
            }
        });
    }

    fn actions(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let tr = |key: &str| shared.tr(key);
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 14.0;
            if widgets::button(ui, tr("settings.reset"))
                .on_hover_text(tr("settings.reset.hint"))
                .clicked()
            {
                self.dialog = Some(Dialog::ConfirmReset);
            }
            if widgets::button(ui, tr("settings.import"))
                .on_hover_text(tr("settings.import.hint"))
                .clicked()
            {
                if let Some(path) = file_dialog(shared, "settings.import.file").pick_file() {
                    self.dialog = Some(Dialog::ConfirmImport(path));
                }
            }
            if widgets::button(ui, tr("settings.export"))
                .on_hover_text(tr("settings.export.hint"))
                .clicked()
            {
                let dialog =
                    file_dialog(shared, "settings.export.file").set_file_name(DEFAULT_FILE_NAME);
                if let Some(path) = dialog.save_file() {
                    out.push(Command::Export(path));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, tr("common.cancel")).clicked() {
                    out.push(Command::Close);
                }
                if widgets::default_button(ui, true, tr("common.save")).clicked() {
                    self.save(&shared.i18n, out);
                }
            });
        });
    }

    fn show_dialog(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let tr = |key: &str| shared.tr(key);
        let mut close = false;
        let mut confirmed = None;
        let mut picked = None;
        Modal::new(egui::Id::unique("dialog")).show(ui.ctx(), |ui| {
            ui.set_width(360.0);
            match dialog {
                Dialog::Colour(target, chosen) => {
                    ui.label(theme::bold(tr(match target {
                        ColourOf::Accent => "settings.accentColor.choose",
                        ColourOf::Icon => "settings.appIconColor.choose",
                    })));
                    colour::picker(ui, chosen);
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if widgets::button(ui, tr("common.cancel")).clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            close = true;
                        }
                        if widgets::default_button(ui, true, tr("common.ok")).clicked()
                            || ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            picked = Some((*target, colour::to_rgb(*chosen)));
                            close = true;
                        }
                    });
                }
                Dialog::Record(slot) => {
                    ui.label(theme::bold(tr("hotkey.title")));
                    ui.label(tr(if *slot == Slot::Held {
                        "hotkey.promptModifier"
                    } else {
                        "hotkey.prompt"
                    }));
                    ui.label(RichText::new(tr("hotkey.waiting")).weak());
                    if widgets::button(ui, tr("common.cancel")).clicked() {
                        out.push(Command::Record(None));
                        close = true;
                    }
                }
                Dialog::ConfirmReset | Dialog::ConfirmImport(_) => {
                    let (title, text) = if matches!(dialog, Dialog::ConfirmReset) {
                        ("settings.reset.confirm.title", "settings.reset.confirm")
                    } else {
                        ("settings.import.confirm.title", "settings.import.confirm")
                    };
                    ui.label(theme::bold(tr(title)));
                    ui.label(tr(text));
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        // "No" is what Enter and Escape choose.
                        let no = widgets::button(ui, tr("common.no"));
                        if no.clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                        {
                            close = true;
                        } else if widgets::button(ui, tr("common.yes")).clicked() {
                            confirmed = Some(match dialog {
                                Dialog::ConfirmImport(path) => Command::Import(path.clone()),
                                _ => Command::Reset,
                            });
                        }
                    });
                }
                Dialog::Info { title, text } => {
                    ui.label(theme::bold(title.as_str()));
                    ui.label(text.as_str());
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if widgets::button(ui, tr("common.ok")).clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                        {
                            close = true;
                        }
                    });
                }
            }
        });
        if let Some((target, value)) = picked {
            *self.colour(target) = value;
        }
        if let Some(command) = confirmed {
            out.push(command);
            // The window shows what was there before, so it goes.
            out.push(Command::Close);
            close = true;
        }
        if close {
            self.dialog = None;
        }
    }
}

fn file_dialog(shared: &Shared, title: &str) -> rfd::FileDialog {
    rfd::FileDialog::new()
        .set_title(shared.tr(title))
        .add_filter(shared.tr("settings.transfer.filter"), &["json"])
}

/// Half of the form.
fn column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(COLUMN_WIDTH, 0.0),
        Layout::top_down(Align::Min),
        |ui| {
            ui.set_width(COLUMN_WIDTH);
            ui.spacing_mut().item_spacing.x = 6.0;
            add(ui);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> SettingsView {
        let mut services: Vec<Service> = ProviderKind::ALL.map(Service::new).into();
        for service in &mut services {
            if service.kind() == ProviderKind::Groq {
                service.model = "kept".into();
            }
        }
        let settings = Settings {
            service_type: "groq".into(),
            ..Settings::default()
        };
        SettingsView::new(
            settings,
            services,
            false,
            Capabilities {
                global_input: true,
                synthetic_input: true,
                screen_capture: true,
            },
        )
    }

    fn i18n() -> I18n {
        I18n::new(Language::English)
    }

    #[test]
    fn shows_the_stored_service_and_model() {
        let view = view();
        assert_eq!(view.text.kind, ProviderKind::Groq);
        assert_eq!(view.text.model, "kept");
        assert_eq!(view.image.kind, ProviderKind::Llm7);
    }

    #[test]
    fn a_wrong_port_stops_saving() {
        let mut view = view();
        view.port = "0".into();
        let mut out = Vec::new();
        view.save(&i18n(), &mut out);
        assert!(out.is_empty());
        assert!(matches!(view.dialog, Some(Dialog::Info { .. })));
    }

    #[test]
    fn saves_the_chosen_models_of_the_selected_services_only() {
        let mut view = view();
        view.models_loaded(ProviderKind::Llm7, Some(vec![ModelInfo::plain("first")]));
        view.text.model = "other".into();
        let mut out = Vec::new();
        view.save(&i18n(), &mut out);
        let Some(Command::SaveSettings {
            settings, services, ..
        }) = out.first()
        else {
            panic!("no save");
        };
        assert_eq!(settings.service_type, "groq");
        assert_eq!(settings.image_service_type, "llm7");
        assert_eq!(services.len(), 2);
    }

    #[test]
    fn a_recorded_shortcut_lands_in_the_slot_asked_for() {
        let mut view = view();
        view.recorded(Some(Hotkey::new(1, 2)));
        assert_eq!(view.draft.hotkey(), Hotkey::DEFAULT_TEXT);
        view.dialog = Some(Dialog::Record(Slot::Image));
        view.recorded(Some(Hotkey::new(1, 2)));
        assert_eq!(view.draft.image_hotkey(), Hotkey::new(1, 2));
        assert!(view.dialog.is_none());
    }
}
