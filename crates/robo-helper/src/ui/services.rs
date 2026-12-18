//! Where each AI service is and how to get into it.

use ai_bridge::{ProviderKind, Service};
use egui::{Align, Button, CentralPanel, Key, Layout, TextEdit, Ui, Vec2};
use robo_core::i18n::I18n;

use super::{Command, Shared};
use crate::theme;

pub const WIDTH: f32 = 470.0;
const FIELD_WIDTH: f32 = 320.0;

/// The kinds in the order of the names shown.
pub fn sorted_kinds(i18n: &I18n) -> Vec<ProviderKind> {
    let mut kinds = ProviderKind::ALL.to_vec();
    kinds.sort_by_key(|kind| kind_name(i18n, *kind).to_lowercase());
    kinds
}

pub fn kind_name(i18n: &I18n, kind: ProviderKind) -> String {
    i18n.get(&format!("service.type.{}", kind.id()))
}

pub struct Services {
    /// The stored services, their keys readable.
    stored: Vec<Service>,
    selected: ProviderKind,
    url: String,
    key: String,
    proxy: bool,
    warning: bool,
}

impl Services {
    pub fn new(stored: Vec<Service>, i18n: &I18n) -> Self {
        let selected = sorted_kinds(i18n)
            .first()
            .copied()
            .unwrap_or(ProviderKind::Llm7);
        let mut view = Self {
            stored,
            selected,
            url: String::new(),
            key: String::new(),
            proxy: false,
            warning: false,
        };
        view.show(selected);
        view
    }

    fn current(&self) -> Option<&Service> {
        self.stored.iter().find(|s| s.kind() == self.selected)
    }

    fn show(&mut self, kind: ProviderKind) {
        self.selected = kind;
        let (url, key, proxy) = self.current().map_or_else(
            || (kind.base_url().to_string(), String::new(), false),
            |s| (s.url.clone(), s.api_key.clone(), s.proxy_enabled),
        );
        self.url = url;
        self.key = key;
        self.proxy = proxy;
        self.warning = false;
    }

    fn changed(&self) -> bool {
        self.current().is_some_and(|s| {
            self.url.trim() != s.url
                || self.key.trim() != s.api_key
                || self.proxy != s.proxy_enabled
        })
    }

    fn save(&mut self, out: &mut Vec<Command>) {
        if self.url.trim().is_empty() {
            self.warning = true;
            return;
        }
        let selected = self.selected;
        let (url, key, proxy) = (
            self.url.trim().to_string(),
            self.key.trim().to_string(),
            self.proxy,
        );
        if let Some(service) = self.stored.iter_mut().find(|s| s.kind() == selected) {
            service.url = url;
            service.api_key = key;
            service.proxy_enabled = proxy;
            out.push(Command::SaveService(Box::new(service.clone())));
        }
        self.show(selected);
    }

    /// Returns the size of the content.
    pub fn ui(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> Vec2 {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::Close);
        }
        CentralPanel::default()
            .show(ui, |ui| {
                let used = ui.vertical(|ui| self.form(ui, shared, out)).response.rect;
                used.size() + Vec2::splat(16.0)
            })
            .inner
    }

    fn form(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let mut selected = self.selected;
        egui::ComboBox::from_id_salt("service")
            .width(220.0)
            .selected_text(kind_name(&shared.i18n, selected))
            .show_ui(ui, |ui| {
                for kind in sorted_kinds(&shared.i18n) {
                    ui.selectable_value(&mut selected, kind, kind_name(&shared.i18n, kind));
                }
            });
        if selected != self.selected {
            self.show(selected);
        }
        ui.add_space(6.0);

        egui::Grid::new("fields").num_columns(2).show(ui, |ui| {
            ui.label(shared.tr("services.url"));
            ui.add_enabled(
                self.selected.custom_url(),
                TextEdit::singleline(&mut self.url).desired_width(FIELD_WIDTH),
            );
            ui.end_row();

            ui.label(shared.tr("services.apiKey"));
            ui.horizontal(|ui| {
                let token = self.selected.token_url();
                let width = if token.is_some() {
                    FIELD_WIDTH - 36.0
                } else {
                    FIELD_WIDTH
                };
                ui.add(
                    TextEdit::singleline(&mut self.key)
                        .password(true)
                        .desired_width(width),
                );
                if let Some(token) = token {
                    let hint = shared.i18n.format("services.apiKey.get", &[token]);
                    let button = Button::new(theme::icon("mdi2a-arrow-top-left", 16.0));
                    if ui.add(button).on_hover_text(hint).clicked() {
                        if let Err(error) = open::that_detached(token) {
                            log::warn!("the browser could not be opened: {error}");
                        }
                    }
                }
            });
            ui.end_row();
        });
        ui.checkbox(&mut self.proxy, shared.tr("services.proxy"));
        if self.warning {
            ui.colored_label(shared.look.error(), shared.tr("services.urlRequired"));
        }
        ui.add_space(6.0);
        ui.with_layout(Layout::top_down(Align::Max), |ui| {
            let enabled = !self.url.trim().is_empty() && self.changed();
            let save = ui.add_enabled(enabled, Button::new(shared.tr("common.save")));
            if save.clicked() || (enabled && ui.input(|i| i.key_pressed(Key::Enter))) {
                self.save(out);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use robo_core::i18n::Language;

    use super::*;

    #[test]
    fn lists_every_kind_by_its_name() {
        let i18n = I18n::new(Language::English);
        let kinds = sorted_kinds(&i18n);
        assert_eq!(kinds.len(), ProviderKind::ALL.len());
        assert_eq!(kinds[0], ProviderKind::AnthropicCompatible);
        assert!(kinds.iter().all(|k| !kind_name(&i18n, *k).starts_with('?')));
    }

    #[test]
    fn saves_only_what_changed_and_has_an_address() {
        let i18n = I18n::new(Language::English);
        let mut view = Services::new(vec![Service::new(ProviderKind::LmStudio)], &i18n);
        view.show(ProviderKind::LmStudio);
        assert!(!view.changed());
        view.key = "k".into();
        assert!(view.changed());
        let mut out = Vec::new();
        view.save(&mut out);
        assert!(matches!(out.as_slice(), [Command::SaveService(s)] if s.api_key == "k"));
        assert!(!view.changed());
        view.url = "  ".into();
        view.save(&mut out);
        assert!(view.warning);
        assert_eq!(out.len(), 1);
    }
}
