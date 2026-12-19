//! Where each AI service is and how to get into it.

use ai_bridge::{ProviderKind, Service};
use egui::{Align, CentralPanel, Frame, Key, Layout, Ui, Vec2};
use robo_core::i18n::I18n;

use super::{widgets, Command, Shared};

pub const WIDTH: f32 = 430.0;
const MARGIN: i8 = 12;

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

    /// Fills in the default address; like any other edit it still has to be saved.
    fn restore_address(&mut self) {
        self.url = self.selected.base_url().into();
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
        let frame = Frame::central_panel(ui.style()).inner_margin(MARGIN);
        CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| {
                let used = ui.vertical(|ui| self.form(ui, shared, out)).response.rect;
                used.size() + Vec2::splat(f32::from(MARGIN) * 2.0)
            })
            .inner
    }

    fn form(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let mut selected = self.selected;
        let width = ui.available_width();
        widgets::choose(
            ui,
            "service",
            &mut selected,
            &sorted_kinds(&shared.i18n),
            width,
            |kind| kind_name(&shared.i18n, kind),
        );
        if selected != self.selected {
            self.show(selected);
        }

        let labels = [shared.tr("services.url"), shared.tr("services.apiKey")];
        let width = widgets::label_width(ui, &labels);
        let [url_label, key_label] = labels;
        widgets::row(ui, width, &url_label, |ui| {
            let field = ui.available_width() - widgets::ICON_BUTTON - ui.spacing().item_spacing.x;
            ui.add(widgets::field(&mut self.url).desired_width(field));
            let default = self.selected.base_url();
            let hint = shared.i18n.format("services.url.reset", &[default]);
            let changed = self.url.trim() != default;
            if widgets::tool_button(ui, changed, "mdi2r-restore", hint).clicked() {
                self.restore_address();
            }
        });
        widgets::row(ui, width, &key_label, |ui| {
            let token = self.selected.token_url();
            let taken = if token.is_some() {
                widgets::ICON_BUTTON + ui.spacing().item_spacing.x
            } else {
                0.0
            };
            let field = ui.available_width() - taken;
            ui.add(
                widgets::field(&mut self.key)
                    .password(true)
                    .desired_width(field),
            );
            if let Some(token) = token {
                let hint = shared.i18n.format("services.apiKey.get", &[token]);
                if widgets::tool_button(ui, true, "mdi2a-arrow-top-left", hint).clicked() {
                    if let Err(error) = open::that_detached(token) {
                        log::warn!("the browser could not be opened: {error}");
                    }
                }
            }
        });
        widgets::checkbox(ui, &mut self.proxy, shared.tr("services.proxy"));
        if self.warning {
            ui.colored_label(shared.look.error(), shared.tr("services.urlRequired"));
        }
        ui.with_layout(Layout::top_down(Align::Max), |ui| {
            let enabled = !self.url.trim().is_empty() && self.changed();
            let save = widgets::default_button(ui, enabled, shared.tr("common.save"));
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
        assert_eq!(kinds[0], ProviderKind::Anthropic);
        assert!(kinds.iter().all(|k| !kind_name(&i18n, *k).starts_with('?')));
    }

    #[test]
    fn restores_the_default_address_of_any_service() {
        let i18n = I18n::new(Language::English);
        let mut stored = Service::new(ProviderKind::Groq);
        stored.url = "http://gateway".into();
        let mut view = Services::new(vec![stored], &i18n);
        view.show(ProviderKind::Groq);
        view.restore_address();
        assert_eq!(view.url, ProviderKind::Groq.base_url());
        assert!(view.changed());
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
