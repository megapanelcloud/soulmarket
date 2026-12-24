//! `/iteminfo`: what the item in the hand is and what to write on a sign for it.

use std::sync::Arc;

use soulshale_plugin::{Component, Ctx, Invocation, ItemStack, Result, Uuid};

use crate::config::Settings;
use crate::item::Item;
use crate::logic::item_names::{Found, find, pretty};
use crate::logic::sign::{AUTOFILL, LINE_WIDTH};
use crate::state::State;
use crate::texts::{self, Tone, line, tell, value};

pub fn run(state: &Arc<State>, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let Some(player) = super::player(state, inv)? else {
        return Ok(0);
    };
    let settings = state.settings();
    let held = ctx.entity(player).slot("weapon.mainhand")?;
    if held.is_empty() {
        tell(&settings, player, Tone::Bad, "iteminfo.empty", []);
        return Ok(0);
    }
    let item = Item::of(&held)?;
    describe(&settings, player, &item);
    let keys = state.item_keys();
    let words = sign_words(&item, &keys)?;
    let text = value(&settings, words.clone());
    tell(&settings, player, Tone::Plain, "iteminfo.sign_line", [text]);
    if words == AUTOFILL {
        tell(&settings, player, Tone::Plain, "iteminfo.question_mark", []);
    }
    Ok(1)
}

/// The item as it is called, its kind when it has its own name, and what is on it. The client
/// shows kinds, enchantments and levels in its language.
fn describe(settings: &Settings, player: Uuid, item: &Item) {
    let mut title = line(settings, item.component());
    if item.custom_name.is_some() {
        let kind = Component::text("  (")
            .append(item.kind())
            .append(Component::text(")"))
            .color(texts::color(settings, Tone::Plain));
        title = title.append(kind);
    }
    texts::send(player, title.into());
    for (enchantment, level) in &item.enchantments {
        let id = enchantment.replace(':', ".");
        let text = Component::text("  • ")
            .append(Component::translatable(format!("enchantment.{id}")))
            .append(Component::text(" "))
            .append(Component::translatable(format!(
                "enchantment.level.{level}"
            )))
            .color(texts::color(settings, Tone::Value));
        texts::send(player, text.into());
    }
}

/// The item's name when writing it names exactly this item, else `?`.
fn sign_words(item: &Item, keys: &[String]) -> Result<String> {
    let name = pretty(&item.key);
    let plain = ItemStack::of(&item.key, 1)?.same(&item.template)?;
    let found = matches!(find(&name, keys), Found::One(key) if key == item.key);
    Ok(if plain && found && name.chars().count() <= LINE_WIDTH {
        name
    } else {
        AUTOFILL.to_owned()
    })
}
