//! Export and import of the whole configuration as one document.

use serde_json::{json, Value};

const FORMAT: &str = "robohelper-configuration";
/// Documents exported by the application this one replaces are read too.
const PREVIOUS_FORMAT: &str = "aihelper-configuration";
const VERSION: u32 = 1;

pub const DEFAULT_FILE_NAME: &str = "robohelper-configuration.json";

/// The stored files, carried verbatim: each is repaired on loading like a hand edited one.
#[derive(Debug, Clone, PartialEq)]
pub struct Sections {
    pub settings: Value,
    pub buttons: Value,
    pub services: Value,
    /// Absent in documents older than the image buttons.
    pub image_buttons: Option<Value>,
}

/// Puts the contents of the four files into one document.
pub fn bundle(
    settings: Option<&str>,
    buttons: Option<&str>,
    services: Option<&str>,
    image_buttons: Option<&str>,
) -> String {
    let read = |file: Option<&str>, empty: Value| {
        file.and_then(|text| serde_json::from_str::<Value>(text).ok())
            .filter(|value| value.is_array() == empty.is_array())
            .filter(|value| value.is_array() || value.is_object())
            .unwrap_or(empty)
    };
    let document = json!({
        "format": FORMAT,
        "version": VERSION,
        "settings": read(settings, json!({})),
        "buttons": read(buttons, json!([])),
        "services": read(services, json!([])),
        "imageButtons": read(image_buttons, json!([])),
    });
    serde_json::to_string_pretty(&document).unwrap_or_default()
}

/// Reads a document, `None` when it is not a configuration of this application.
pub fn parse(json: &str) -> Option<Sections> {
    let mut document: Value = serde_json::from_str(json).ok()?;
    let format = document.get("format")?.as_str()?;
    if format != FORMAT && format != PREVIOUS_FORMAT {
        return None;
    }
    let mut take = |name: &str, array: bool| {
        document
            .get_mut(name)
            .filter(|value| {
                if array {
                    value.is_array()
                } else {
                    value.is_object()
                }
            })
            .map(Value::take)
    };
    Some(Sections {
        settings: take("settings", false)?,
        buttons: take("buttons", true)?,
        services: take("services", true)?,
        image_buttons: take("imageButtons", true),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_the_files_there_and_back() {
        let document = bundle(
            Some(r#"{"language":"ru"}"#),
            Some("[1]"),
            None,
            Some("broken"),
        );
        let sections = parse(&document).unwrap();
        assert_eq!(sections.settings, json!({"language": "ru"}));
        assert_eq!(sections.buttons, json!([1]));
        assert_eq!(sections.services, json!([]));
        assert_eq!(sections.image_buttons, Some(json!([])));
    }

    #[test]
    fn reads_what_the_previous_application_exported() {
        let old = r#"{"format":"aihelper-configuration","version":1,
            "settings":{},"buttons":[],"services":[]}"#;
        assert_eq!(parse(old).unwrap().image_buttons, None);
    }

    #[test]
    fn refuses_what_is_not_a_configuration() {
        for json in [
            "",
            "[]",
            "{}",
            r#"{"format":"other","settings":{},"buttons":[],"services":[]}"#,
            r#"{"format":"robohelper-configuration","settings":[],"buttons":[],"services":[]}"#,
            r#"{"format":"robohelper-configuration","settings":{},"buttons":[]}"#,
        ] {
            assert_eq!(parse(json), None, "{json}");
        }
    }
}
