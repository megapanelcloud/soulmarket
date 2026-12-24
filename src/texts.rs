//! What players read. Chat is translated by the server for each player; signs and menus are
//! shared or cannot be translated, so they use the language of the config.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use soulshale_plugin::{Component, Player, Text, TextColor, Uuid, translations};

use crate::config::Settings;
use crate::logic::text::fill;

/// The English texts, for a language or key the server does not know.
static ENGLISH: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../lang/en_us.json")).unwrap_or_default()
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Good,
    Bad,
    Accent,
    Value,
}

pub fn color(settings: &Settings, tone: Tone) -> TextColor {
    let colors = &settings.colors;
    let name = match tone {
        Tone::Plain => &colors.text,
        Tone::Good => &colors.good,
        Tone::Bad => &colors.bad,
        Tone::Accent => &colors.accent,
        Tone::Value => &colors.value,
    };
    parse_color(name)
}

/// A color name or `#rrggbb`; white for nonsense.
pub fn parse_color(name: &str) -> TextColor {
    TextColor::parse(name).unwrap_or_else(|| {
        TextColor::parse("white").unwrap_or_else(|| TextColor::from(soulshale_plugin::Color::WHITE))
    })
}

/// A value inside a message.
pub fn value(settings: &Settings, text: impl Into<String>) -> Component {
    Component::text(text).color(color(settings, Tone::Value))
}

/// A translated sentence of the plugin.
pub fn sentence(
    settings: &Settings,
    tone: Tone,
    key: &str,
    args: impl IntoIterator<Item = Component>,
) -> Component {
    Component::translatable(format!("soulmarket.{key}"))
        .color(color(settings, tone))
        .args(args)
}

/// A line of chat under the plugin's mark.
pub fn line(settings: &Settings, body: Component) -> Component {
    let mark = Component::text("Market » ").color(color(settings, Tone::Accent));
    Component::text("").append(mark).append(body)
}

/// Sends a sentence to a player who is online.
pub fn tell(
    settings: &Settings,
    player: Uuid,
    tone: Tone,
    key: &str,
    args: impl IntoIterator<Item = Component>,
) {
    let text = Text::from(line(settings, sentence(settings, tone, key, args)));
    send(player, text);
}

pub fn send(player: Uuid, text: Text) {
    // A player who left has nothing to read.
    let _ = Player::new(player).send(text);
}

/// A sentence in the language of the config, for signs, menus and the console.
pub fn local(settings: &Settings, key: &str, args: &[&str]) -> String {
    let full = format!("soulmarket.{key}");
    let pattern = translations::pattern(&full, &settings.language)
        .ok()
        .or_else(|| ENGLISH.get(&full).cloned())
        .unwrap_or(full);
    fill(&pattern, args)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn keys(json: &str) -> BTreeSet<String> {
        let map: BTreeMap<String, String> = serde_json::from_str(json).unwrap();
        map.into_keys().collect()
    }

    #[test]
    fn every_language_has_every_text() {
        let english = keys(include_str!("../lang/en_us.json"));
        assert_eq!(keys(include_str!("../lang/de_de.json")), english);
    }

    /// Every `soulmarket.` key the code names exists.
    #[test]
    fn the_code_names_only_known_keys() {
        let english = &*ENGLISH;
        let mut unknown = Vec::new();
        let mut folders = vec![std::path::PathBuf::from("src")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap();
                for part in source.split("\"#").skip(1) {
                    let key = part.split('"').next().unwrap_or_default();
                    let is_key = !key.is_empty()
                        && key.contains('.')
                        && key.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_');
                    if is_key && !english.contains_key(&format!("soulmarket.{key}")) {
                        unknown.push(key.to_owned());
                    }
                }
            }
        }
        assert!(unknown.is_empty(), "{unknown:?}");
    }
}
