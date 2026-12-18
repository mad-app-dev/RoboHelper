//! The action buttons: a prompt with placeholders, its name and icon.

use ai_bridge::ReasoningLevel;
use serde::{Deserialize, Serialize};

use crate::i18n::{I18n, Language};
use crate::icons;

pub const TEXT: &str = "{TEXT}";
pub const LANGUAGE: &str = "{LANGUAGE}";
pub const ADD_TEXT: &str = "{ADD_TEXT}";

/// Fills the placeholders of a prompt.
pub fn render(prompt: &str, selected: &str, extra: &str, language: Language) -> String {
    prompt
        .replace(LANGUAGE, language.english_name())
        .split(TEXT)
        // The extra text goes into the pieces between the selections, so that neither
        // insertion is read for placeholders of the other.
        .map(|piece| piece.replace(ADD_TEXT, extra))
        .collect::<Vec<_>>()
        .join(selected)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ActionButton {
    pub name: String,
    pub prompt: String,
    pub icon: String,
    pub ask_extra_text: bool,
    pub reasoning_level: ReasoningLevel,
    /// Set while the button is still one of the shipped ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset_key: Option<String>,
}

impl ActionButton {
    pub fn new() -> Self {
        Self {
            icon: icons::FALLBACK.into(),
            ..Self::default()
        }
    }
}

/// Which of the two sets: for selected text or for a region of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Text,
    Image,
}

struct Preset {
    key: &'static str,
    prompt: &'static str,
    icon: &'static str,
    ask_extra_text: bool,
}

const fn preset(key: &'static str, icon: &'static str, prompt: &'static str) -> Preset {
    Preset {
        key,
        prompt,
        icon,
        ask_extra_text: false,
    }
}

const TEXT_PRESETS: &[Preset] = &[
    preset(
        "preset.shorten",
        "mdi2a-arrow-collapse-vertical",
        "Shorten the text to a single paragraph (600 characters maximum, spaces included). \
         Remove all filler: introductory constructions, repetitions, rhetorical questions, \
         value judgements and unnecessary examples. Keep only the bare facts, the key figures, \
         dates, names and the logic of cause and effect. Structure: thesis - arguments - conclusion. \
         No bullet lists, one continuous paragraph only. Style: informational, neutral, as dense as \
         possible. Answer me in {LANGUAGE}. Here is the text: {TEXT}",
    ),
    preset(
        "preset.simplify",
        "mdi2l-lightbulb-on-outline",
        "Rewrite the text in the simplest and clearest language possible. Use short sentences. \
         Replace every complex term with an everyday equivalent. Explain it so that someone \
         without special knowledge or training understands. Remove everything unnecessary - keep \
         only the essence. Produce one paragraph of up to 300 characters. No judgements, only \
         facts, stated plainly and vividly. Answer me in {LANGUAGE}. Here is the text: {TEXT}",
    ),
    preset(
        "preset.explain",
        "mdi2b-brain",
        "Analyse the text and carry out three tasks:\n\
         Terms: find and list every complex or specialised term in the text. Give each one a short \
         and maximally clear explanation, using analogies or plain words.\n\
         Difficult fragments: identify the thoughts or constructions that are hardest to grasp and \
         explain them in accessible language.\n\
         Short summary: at the very end, write an overall summary of the text in plain words.\n\
         The whole answer must not exceed 300 characters, spaces included.\n\
         Answer me in {LANGUAGE}. Here is the text: {TEXT}",
    ),
    Preset {
        ask_extra_text: true,
        ..preset(
            "preset.ask",
            "mdi2h-help",
            "Answer the question about the text. Answer me in {LANGUAGE}. \
             Here is the text: {TEXT}. My question: {ADD_TEXT}",
        )
    },
    preset(
        "preset.translate",
        "mdi2t-translate",
        "Translate the following text into {LANGUAGE}. Preserve original formatting, \
         ensure natural phrasing, and maintain accurate domain terminology. Text: {TEXT}",
    ),
    preset(
        "preset.fix",
        "mdi2s-spellcheck",
        "Fix all spelling, grammar, and punctuation errors in the text while improving overall \
         readability. Retain original meaning and tone. Respond in {LANGUAGE}. Text: {TEXT}",
    ),
    preset(
        "preset.structure",
        "mdi2f-format-list-bulleted",
        "Reorganize the following text into clean, structured bullet points grouped by key ideas. \
         Respond in {LANGUAGE}. Text: {TEXT}",
    ),
];

const IMAGE_PRESETS: &[Preset] = &[
    preset(
        "preset.image.what",
        "mdi2e-eye",
        "Look at the image and explain what it shows. Say what it is, where it appears to come \
         from - a program, a document, a web page, a message - and what is actually going on \
         in it. Read the text that carries the meaning and use it; name any error, warning or \
         unusual state you can see. Leave out decoration and anything you are guessing at. \
         One paragraph of up to 600 characters. Answer me in {LANGUAGE}.",
    ),
    preset(
        "preset.image.text",
        "mdi2t-text-recognition",
        "Transcribe every piece of text visible in the image, exactly as it is written. Keep the \
         original language, wording, spelling and capitalisation - do not translate, correct \
         or rephrase anything. Preserve the structure as far as plain text allows: keep line \
         breaks, headings and lists, and render a table as a Markdown table. Read code, \
         identifiers, paths and numbers character by character. Output the transcription and \
         nothing else - no commentary, no description of the image. If there is no readable \
         text, answer with nothing at all.",
    ),
    preset(
        "preset.image.translate",
        "mdi2t-translate",
        "Translate all text visible in the image into {LANGUAGE}. Preserve the original structure: \
         headings, lists, the order things appear in, and a table as a Markdown table. Keep \
         the terminology accurate and the phrasing natural. Leave code, identifiers, file \
         paths, commands and proper names as they are. Output the translation alone, with no \
         commentary.",
    ),
    Preset {
        ask_extra_text: true,
        ..preset(
            "preset.image.ask",
            "mdi2h-help",
            "Answer the question about the image. Base the answer only on what the image actually \
             shows, reading any text on it that bears on the question; if it does not show enough \
             to answer, say so plainly instead of guessing. Answer me in {LANGUAGE}. \
             My question: {ADD_TEXT}",
        )
    },
];

impl ButtonKind {
    fn presets(self) -> &'static [Preset] {
        match self {
            ButtonKind::Text => TEXT_PRESETS,
            ButtonKind::Image => IMAGE_PRESETS,
        }
    }

    /// The shipped buttons, named in the given language.
    pub fn defaults(self, i18n: &I18n) -> Vec<ActionButton> {
        self.presets()
            .iter()
            .map(|preset| ActionButton {
                name: i18n.get(preset.key),
                prompt: preset.prompt.into(),
                icon: preset.icon.into(),
                ask_extra_text: preset.ask_extra_text,
                reasoning_level: ReasoningLevel::None,
                preset_key: Some(preset.key.into()),
            })
            .collect()
    }

    /// Reads a stored list; the defaults stand in for a missing, broken or empty one.
    pub fn load(self, json: Option<&str>, i18n: &I18n) -> Vec<ActionButton> {
        let stored: Option<Vec<ActionButton>> =
            json.and_then(|json| serde_json::from_str(json).ok());
        match stored.filter(|buttons| !buttons.is_empty()) {
            Some(mut buttons) => {
                self.adopt_preset_keys(&mut buttons);
                relabel(&mut buttons, i18n);
                buttons
            }
            None => self.defaults(i18n),
        }
    }

    /// Recognises shipped buttons stored without their key, by prompt and name.
    fn adopt_preset_keys(self, buttons: &mut [ActionButton]) {
        for button in buttons {
            if button.preset_key.as_deref().is_some_and(|k| !k.is_empty()) {
                continue;
            }
            button.preset_key = self
                .presets()
                .iter()
                .find(|preset| {
                    preset.prompt == button.prompt && is_preset_name(preset.key, &button.name)
                })
                .map(|preset| preset.key.to_string());
        }
    }
}

fn is_preset_name(key: &str, name: &str) -> bool {
    Language::ALL
        .into_iter()
        .any(|language| I18n::new(language).get(key) == name)
}

/// Shipped buttons the user has not renamed follow the interface language.
pub fn relabel(buttons: &mut [ActionButton], i18n: &I18n) {
    for button in buttons {
        let Some(key) = button.preset_key.as_deref().filter(|key| !key.is_empty()) else {
            continue;
        };
        if is_preset_name(key, &button.name) {
            button.name = i18n.get(key);
        }
    }
}

pub fn to_json(buttons: &[ActionButton]) -> String {
    serde_json::to_string_pretty(buttons).unwrap_or_else(|_| "[]".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english() -> I18n {
        I18n::new(Language::English)
    }

    fn russian() -> I18n {
        I18n::new(Language::Russian)
    }

    #[test]
    fn fills_the_placeholders_without_reading_what_was_inserted() {
        assert_eq!(
            render(
                "{LANGUAGE}: {TEXT} / {ADD_TEXT}",
                "{LANGUAGE} {ADD_TEXT}",
                "{TEXT}",
                Language::Russian
            ),
            "Russian: {LANGUAGE} {ADD_TEXT} / {TEXT}"
        );
        assert_eq!(
            render("{TARGET_LANGUAGE}", "", "", Language::English),
            "{TARGET_LANGUAGE}"
        );
    }

    #[test]
    fn the_shipped_buttons_have_names_prompts_and_real_icons() {
        for kind in [ButtonKind::Text, ButtonKind::Image] {
            for button in kind.defaults(&russian()) {
                assert!(!button.name.starts_with('?'), "{button:?}");
                assert!(icons::exists(&button.icon), "{}", button.icon);
                assert!(button.prompt.contains("{TEXT}") || kind == ButtonKind::Image);
            }
        }
        assert_eq!(ButtonKind::Text.defaults(&english()).len(), 7);
        assert_eq!(ButtonKind::Image.defaults(&english()).len(), 4);
    }

    #[test]
    fn stands_in_the_defaults_for_nothing_usable() {
        for json in [None, Some(""), Some("[]"), Some("{}"), Some("nonsense")] {
            assert_eq!(
                ButtonKind::Image.load(json, &english()),
                ButtonKind::Image.defaults(&english())
            );
        }
    }

    #[test]
    fn follows_the_language_unless_renamed() {
        let mut buttons = ButtonKind::Text.defaults(&english());
        buttons[0].name = "Mine".into();
        relabel(&mut buttons, &russian());
        assert_eq!(buttons[0].name, "Mine");
        assert_eq!(buttons[1].name, "Упростить");
    }

    #[test]
    fn recognises_a_shipped_button_stored_without_its_key() {
        let mut stored = ButtonKind::Text.defaults(&russian());
        stored.iter_mut().for_each(|b| b.preset_key = None);
        stored[1].prompt.push('!');
        let loaded = ButtonKind::Text.load(Some(&to_json(&stored)), &english());
        assert_eq!(loaded[0].name, "Shorten");
        assert_eq!(loaded[1].preset_key, None);
        assert_eq!(loaded[1].name, "Упростить");
    }

    #[test]
    fn reads_the_stored_format() {
        let json = r#"[{"name":"n","prompt":"p","icon":"mdi2e-eye","askExtraText":true,
            "reasoningLevel":"HIGH"},{"name":"old","reasoning":true}]"#;
        let buttons = ButtonKind::Text.load(Some(json), &english());
        assert!(buttons[0].ask_extra_text);
        assert_eq!(buttons[0].reasoning_level, ReasoningLevel::High);
        assert_eq!(buttons[1].reasoning_level, ReasoningLevel::None);
    }
}
