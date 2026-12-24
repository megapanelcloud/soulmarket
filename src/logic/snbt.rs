//! The few things read out of the text form of item data.

/// The plain text of a text component: a string, or the `text` of every part.
pub fn plain_text(snbt: &str) -> String {
    let snbt = snbt.trim();
    if let Some(text) = quoted(snbt) {
        return text.0;
    }
    let mut out = String::new();
    let mut rest = snbt;
    while let Some(at) = rest.find("text") {
        let after = rest.get(at + 4..).unwrap_or_default();
        let after = after
            .strip_prefix(['"', '\''])
            .unwrap_or(after)
            .trim_start();
        rest = after;
        if let Some(value) = after.strip_prefix(':')
            && let Some((text, left)) = quoted(value.trim_start())
        {
            out.push_str(&text);
            rest = left;
        }
    }
    out
}

/// The translation key of a component.
pub fn translate_key(snbt: &str) -> Option<String> {
    let at = snbt.find("translate")?;
    let after = snbt.get(at + "translate".len()..)?;
    let after = after
        .strip_prefix(['"', '\''])
        .unwrap_or(after)
        .trim_start();
    Some(quoted(after.strip_prefix(':')?.trim_start())?.0)
}

/// Every `key: number` of a compound, e.g. the enchantments with their levels.
pub fn levels(snbt: &str) -> Vec<(String, u32)> {
    let mut found = Vec::new();
    for part in snbt.split([',', '{', '}']) {
        let Some((key, value)) = part.rsplit_once(':') else {
            continue;
        };
        let key = key.trim().trim_matches(['"', '\'']);
        if let Ok(level) = value.trim().parse()
            && !key.is_empty()
        {
            found.push((key.to_owned(), level));
        }
    }
    found
}

/// A string in quotes at the start of `text`, and what follows it.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut chars = text.char_indices();
    let (_, quote) = chars.next().filter(|(_, c)| matches!(c, '"' | '\''))?;
    let mut out = String::new();
    let mut escaped = false;
    for (at, c) in chars {
        if escaped {
            out.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return Some((out, text.get(at + 1..).unwrap_or_default()));
        } else {
            out.push(c);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_of_components() {
        assert_eq!(plain_text("\"Excalibur\""), "Excalibur");
        assert_eq!(plain_text("'It\\'s'"), "It's");
        assert_eq!(plain_text("{text:\"A\",extra:[{text:\"B\"}]}"), "AB");
        assert_eq!(plain_text("{\"text\":\"context\",italic:0b}"), "context");
        assert_eq!(plain_text("{translate:\"x\"}"), "");
        assert_eq!(
            translate_key("{translate:\"item.minecraft.stick\"}").as_deref(),
            Some("item.minecraft.stick")
        );
        assert_eq!(translate_key("\"x\""), None);
    }

    #[test]
    fn enchantment_levels() {
        assert_eq!(
            levels("{\"minecraft:sharpness\":5,\"minecraft:mending\":1}"),
            [
                ("minecraft:sharpness".to_owned(), 5),
                ("minecraft:mending".to_owned(), 1)
            ]
        );
        assert!(levels("{}").is_empty());
    }
}
