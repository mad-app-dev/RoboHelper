//! The settings window. It edits a copy: nothing takes effect until saved.

use std::time::{Duration, Instant};

use ai_bridge::{ModelInfo, ProviderKind, ProxyKind, Service};
use egui::{Align, Button, CentralPanel, Frame, Key, Layout, Modal, Panel, RichText, Ui, Vec2};
use robo_core::config::DEFAULT_FILE_NAME;
use robo_core::hotkey::Hotkey;
use robo_core::i18n::{I18n, Language};
use robo_core::settings::{MiniButtonStyle, Settings, Theme};

use super::services::{kind_name, sorted_kinds};
use super::{failure_text, Command, Shared, Slot, TestOutcome};
use crate::platform::Capabilities;
use crate::theme;

pub const WIDTH: f32 = 580.0;
const COMBO_WIDTH: f32 = 300.0;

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

enum Dialog {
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
    /// When a shortcut was last recorded or abandoned.
    recorded_at: Option<Instant>,
}

/// The key that ended a recording reaches the window too, possibly after the recorder
/// reported it.
const RECORDED_KEY_LAG: Duration = Duration::from_millis(300);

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
            recorded_at: None,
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
        self.recorded_at = Some(Instant::now());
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
        let just_recorded = self
            .recorded_at
            .is_some_and(|at| at.elapsed() < RECORDED_KEY_LAG);
        if self.dialog.is_none() && !just_recorded && ui.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::Close);
        }
        // A service that never listed its models is asked once.
        for images in [false, true] {
            let kind = self.block(images).kind;
            if !self.asked.contains(&kind) && !self.service(kind).has_usable_model_list() {
                self.asked.push(kind);
                self.load_models(images, &shared.i18n, out);
            }
        }

        let frame = Frame::central_panel(ui.style()).inner_margin(10);
        let bottom = Panel::bottom("actions")
            .frame(frame)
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
        content.inner + bottom_height + 24.0
    }

    fn form(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let tr = |key: &str| shared.tr(key);
        egui::Grid::new("general")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(tr("settings.language"));
                let mut language = Language::by_code(&self.draft.language);
                combo(ui, "language", &mut language, &Language::ALL, |l| {
                    tr(&format!("language.{}", l.code()))
                });
                self.draft.language = language.code().into();
                ui.end_row();

                ui.label(tr("settings.theme"));
                let mut chosen = Theme::by_id(&self.draft.theme);
                combo(ui, "theme", &mut chosen, &Theme::ALL, |t| {
                    tr(&format!("theme.{}", t.id()))
                });
                self.draft.theme = chosen.id().into();
                ui.end_row();

                ui.label(tr("settings.accentColor"));
                colour_button(ui, &mut self.draft.accent_color)
                    .on_hover_text(tr("settings.accentColor.choose"));
                ui.end_row();

                ui.label(tr("settings.appIconColor"));
                colour_button(ui, &mut self.draft.tray_icon_color)
                    .on_hover_text(tr("settings.appIconColor.choose"));
                ui.end_row();
            });
        ui.checkbox(&mut self.draft.show_tooltips, tr("settings.tooltips"));
        ui.checkbox(&mut self.autostart, tr("settings.autostart"));

        section(ui, &tr("settings.aiGroup"), |ui| {
            self.service_block(ui, shared, false, out);
        });
        section(ui, &tr("settings.imageAiGroup"), |ui| {
            self.service_block(ui, shared, true, out);
        });
        section(ui, &tr("settings.hotkeysGroup"), |ui| {
            if !self.capabilities.global_input {
                ui.add(egui::Label::new(tr("wayland.notice")).wrap());
                return;
            }
            self.hotkey_row(ui, shared, Slot::Text, "settings.hotkey.after", out);
            hint(ui, &tr("settings.hotkey.after.hint"));
            self.hotkey_row(ui, shared, Slot::Held, "settings.hotkey.before", out);
            hint(ui, &tr("settings.hotkey.before.hint"));
            self.hotkey_row(ui, shared, Slot::Image, "settings.hotkey.image", out);
            hint(ui, &tr("settings.hotkey.image.hint"));
            ui.checkbox(&mut self.draft.lasso_enabled, tr("settings.lasso"));
        });
        section(ui, &tr("settings.miniButtons"), |ui| {
            let mut style = self.draft.mini_button_style();
            ui.horizontal(|ui| {
                for choice in MiniButtonStyle::ALL {
                    let label = tr(&format!("settings.miniButtons.{}", choice.id()));
                    ui.radio_value(&mut style, choice, label);
                }
            });
            self.draft.mini_button_style = style.id().into();
        });
        section(ui, &tr("proxy.title"), |ui| {
            egui::Grid::new("proxy").num_columns(2).show(ui, |ui| {
                ui.label(tr("proxy.type"));
                let mut kind = self.draft.proxy_kind();
                let kinds = [ProxyKind::Socks5, ProxyKind::Socks4, ProxyKind::Http];
                combo(ui, "proxy-type", &mut kind, &kinds, |k| {
                    tr(&format!("proxy.type.{}", k.id()))
                });
                if kind != self.draft.proxy_kind() {
                    self.port = kind.default_port().to_string();
                }
                self.draft.proxy_type = kind.id().into();
                ui.end_row();

                ui.label(tr("proxy.host"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.draft.proxy_host)
                        .desired_width(COMBO_WIDTH),
                );
                ui.end_row();

                ui.label(tr("proxy.port"));
                ui.add(egui::TextEdit::singleline(&mut self.port).desired_width(70.0));
                ui.end_row();
            });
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
        egui::Grid::new(id).num_columns(2).show(ui, |ui| {
            ui.label(shared.tr("settings.service"));
            let mut selected = kind;
            combo(
                ui,
                (id, "service"),
                &mut selected,
                &sorted_kinds(&shared.i18n),
                |k| kind_name(&shared.i18n, k),
            );
            ui.end_row();

            ui.label(shared.tr("settings.model"));
            ui.horizontal(|ui| {
                let chosen = &mut self.block(images).model;
                let label = offered
                    .iter()
                    .find(|m| &m.id == chosen)
                    .map(|m| model_label(&shared.i18n, m))
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt((id, "model"))
                    .width(COMBO_WIDTH)
                    .truncate()
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for model in &offered {
                            let label = model_label(&shared.i18n, model);
                            ui.selectable_value(chosen, model.id.clone(), label);
                        }
                    });

                let idle = self.block(images).status != Status::Testing;
                let key = if images {
                    "settings.model.test.image"
                } else {
                    "settings.model.test"
                };
                let test = Button::new(theme::icon("mdi2c-connection", 16.0));
                let model = self.block(images).model.clone();
                if ui
                    .add_enabled(idle && !model.is_empty(), test)
                    .on_hover_text(shared.tr(key))
                    .clicked()
                {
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
                let reload = Button::new(theme::icon("mdi2r-refresh", 16.0));
                if ui
                    .add(reload)
                    .on_hover_text(shared.tr("settings.model.reload"))
                    .clicked()
                {
                    self.load_models(images, &shared.i18n, out);
                }
            });
            ui.end_row();

            if selected != kind {
                self.block(images).kind = selected;
                self.adopt(images);
            }
        });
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
        hint(ui, &status);
    }

    fn hotkey_row(
        &mut self,
        ui: &mut Ui,
        shared: &Shared,
        slot: Slot,
        label: &str,
        out: &mut Vec<Command>,
    ) {
        let hotkey = match slot {
            Slot::Text => self.draft.hotkey(),
            Slot::Image => self.draft.image_hotkey(),
            Slot::Held => self.draft.held_hotkey(),
        };
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(220.0, 20.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(220.0);
                    ui.label(shared.tr(label));
                },
            );
            let described = if hotkey.is_assigned() {
                hotkey.describe()
            } else {
                shared.tr("settings.hotkey.none")
            };
            let button = Button::new(described).min_size(Vec2::new(230.0, 0.0));
            let response = ui.add(button);
            if response.clicked() {
                // Otherwise Space or Enter being recorded would press the button again.
                response.surrender_focus();
                self.dialog = Some(Dialog::Record(slot));
                out.push(Command::Record(Some(slot)));
            }
            let clear = Button::new(theme::icon("mdi2c-close", 14.0));
            if ui
                .add(clear)
                .on_hover_text(shared.tr("settings.hotkey.clear"))
                .clicked()
            {
                self.set_slot(slot, Hotkey::NONE);
            }
        });
    }

    fn actions(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let tr = |key: &str| shared.tr(key);
        ui.horizontal(|ui| {
            if ui
                .button(tr("settings.reset"))
                .on_hover_text(tr("settings.reset.hint"))
                .clicked()
            {
                self.dialog = Some(Dialog::ConfirmReset);
            }
            if ui
                .button(tr("settings.import"))
                .on_hover_text(tr("settings.import.hint"))
                .clicked()
            {
                if let Some(path) = file_dialog(shared, "settings.import.file").pick_file() {
                    self.dialog = Some(Dialog::ConfirmImport(path));
                }
            }
            if ui
                .button(tr("settings.export"))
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
                if ui.button(tr("common.cancel")).clicked() {
                    out.push(Command::Close);
                }
                if ui.button(tr("common.save")).clicked() {
                    self.save(&shared.i18n, out);
                }
            });
        });
    }

    fn show_dialog(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let tr = |key: &str| shared.tr(key);
        let mut close = false;
        let mut confirmed = None;
        Modal::new(egui::Id::unique("dialog")).show(ui.ctx(), |ui| {
            ui.set_width(360.0);
            match dialog {
                Dialog::Record(slot) => {
                    ui.label(RichText::new(tr("hotkey.title")).strong());
                    ui.label(tr(if *slot == Slot::Held {
                        "hotkey.promptModifier"
                    } else {
                        "hotkey.prompt"
                    }));
                    ui.label(RichText::new(tr("hotkey.waiting")).weak());
                    if ui.button(tr("common.cancel")).clicked() {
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
                    ui.label(RichText::new(tr(title)).strong());
                    ui.label(tr(text));
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        // "No" is what Enter and Escape choose.
                        let no = ui.button(tr("common.no"));
                        if no.clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                        {
                            close = true;
                        } else if ui.button(tr("common.yes")).clicked() {
                            confirmed = Some(match dialog {
                                Dialog::ConfirmImport(path) => Command::Import(path.clone()),
                                _ => Command::Reset,
                            });
                        }
                    });
                }
                Dialog::Info { title, text } => {
                    ui.label(RichText::new(title).strong());
                    ui.label(text);
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if ui.button(tr("common.ok")).clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                        {
                            close = true;
                        }
                    });
                }
            }
        });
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

fn combo<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut T,
    choices: &[T],
    name: impl Fn(T) -> String,
) {
    egui::ComboBox::from_id_salt(id)
        .width(COMBO_WIDTH)
        .selected_text(name(*selected))
        .show_ui(ui, |ui| {
            for &choice in choices {
                ui.selectable_value(selected, choice, name(choice));
            }
        });
}

fn colour_button(ui: &mut Ui, colour: &mut u32) -> egui::Response {
    let mut rgb = [(*colour >> 16) as u8, (*colour >> 8) as u8, *colour as u8];
    let response = ui.color_edit_button_srgb(&mut rgb);
    *colour = u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]);
    response
}

fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).strong());
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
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
