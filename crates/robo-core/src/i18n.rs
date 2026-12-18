//! Interface texts in the languages the application ships with.

use std::collections::HashMap;

const ENGLISH: &str = include_str!("../assets/messages.properties");
const RUSSIAN: &str = include_str!("../assets/messages_ru.properties");

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Russian,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::Russian];

    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Russian => "ru",
        }
    }

    pub fn by_code(code: &str) -> Self {
        match code {
            "ru" => Language::Russian,
            _ => Language::English,
        }
    }

    /// The name a model is told to answer in.
    pub fn english_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Russian => "Russian",
        }
    }
}

#[derive(Debug, Clone)]
pub struct I18n {
    language: Language,
    texts: HashMap<&'static str, String>,
}

impl I18n {
    pub fn new(language: Language) -> Self {
        let bundle = match language {
            Language::English => ENGLISH,
            Language::Russian => RUSSIAN,
        };
        Self {
            language,
            texts: parse(bundle),
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    /// The text of the key, or the key between question marks so that a typo is visible.
    pub fn get(&self, key: &str) -> String {
        self.texts
            .get(key)
            .cloned()
            .unwrap_or_else(|| format!("?{key}?"))
    }

    /// The text with its `%s` and `%d` placeholders filled in order.
    pub fn format(&self, key: &str, arguments: &[&str]) -> String {
        let mut text = self.get(key);
        let mut from = 0;
        for argument in arguments {
            let next = ["%s", "%d"]
                .iter()
                .filter_map(|mark| text[from..].find(mark))
                .min();
            let Some(at) = next.map(|at| from + at) else {
                break;
            };
            text.replace_range(at..at + 2, argument);
            // An argument holding a placeholder of its own is left as it is.
            from = at + argument.len();
        }
        text
    }
}

fn parse(bundle: &'static str) -> HashMap<&'static str, String> {
    bundle
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.replace("\\n", "\n")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(bundle: &'static str) -> Vec<&'static str> {
        let mut keys: Vec<_> = parse(bundle).into_keys().collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn both_bundles_define_the_same_keys() {
        assert_eq!(keys(ENGLISH), keys(RUSSIAN));
        assert!(keys(ENGLISH).len() > 150);
    }

    #[test]
    fn fills_placeholders_in_order() {
        let i18n = I18n::new(Language::English);
        assert_eq!(
            i18n.format("settings.model.loaded", &["7"]),
            "7 models available"
        );
        assert_eq!(
            i18n.format("settings.model.test.done", &["100%s", "Yes", "No"]),
            "The model \"100%s\" accepts text and answers with text.\n\nReasoning: Yes\nStreaming: No"
        );
    }

    #[test]
    fn reads_each_language() {
        assert_eq!(I18n::new(Language::Russian).get("common.yes"), "Да");
        assert_eq!(I18n::new(Language::English).get("common.yes"), "Yes");
        assert_eq!(I18n::new(Language::English).get("no.such"), "?no.such?");
        assert_eq!(Language::by_code("ru"), Language::Russian);
        assert_eq!(Language::by_code("de"), Language::English);
    }
}
