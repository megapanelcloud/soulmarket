//! The item a shop trades: exactly this one, with all its data.

use soulshale_plugin::{Component, ItemStack, Result};

use crate::logic::item_names::{fit, pretty};
use crate::logic::{sign, snbt};

#[derive(Debug)]
pub struct Item {
    /// One of it.
    pub template: ItemStack,
    pub key: String,
    pub custom_name: Option<String>,
    /// The translation key of the item type.
    pub translation: Option<String>,
    pub enchantments: Vec<(String, u32)>,
    pub max_stack: u32,
}

impl Item {
    /// One of the stack's item.
    pub fn of(stack: &ItemStack) -> Result<Item> {
        let template = stack.try_clone()?;
        template.set_count(1)?;
        let part = |name: &str| template.component(name).ok();
        let nbt = template.to_snbt()?;
        let key = snbt_id(&nbt).unwrap_or_else(|| "minecraft:air".to_owned());
        let enchantments = ["minecraft:enchantments", "minecraft:stored_enchantments"]
            .into_iter()
            .filter_map(part)
            .flat_map(|e| snbt::levels(&e))
            .collect();
        Ok(Item {
            custom_name: part("minecraft:custom_name")
                .map(|t| sign::clean(&snbt::plain_text(&t)))
                .filter(|n| !n.is_empty()),
            translation: part("minecraft:item_name").and_then(|t| snbt::translate_key(&t)),
            max_stack: part("minecraft:max_stack_size")
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(64),
            enchantments,
            key,
            template,
        })
    }

    /// The item of a shop's data.
    pub fn parse(snbt: &str) -> Result<Item> {
        Item::of(&ItemStack::from_snbt(snbt)?)
    }

    pub fn snbt(&self) -> Result<String> {
        self.template.to_snbt()
    }

    /// Whether a stack is this item, data and all.
    pub fn is(&self, stack: &ItemStack) -> bool {
        !stack.is_empty() && self.template.same(stack).unwrap_or(false)
    }

    /// The name in plain words: the custom name or the item type.
    pub fn name(&self) -> String {
        self.custom_name
            .clone()
            .unwrap_or_else(|| pretty(&self.key))
    }

    /// The last line of the sign. Enchanted items are marked.
    pub fn sign_name(&self) -> String {
        let mark = if self.enchantments.is_empty() {
            ""
        } else {
            "✦ "
        };
        let width = sign::LINE_WIDTH.saturating_sub(mark.chars().count());
        format!("{mark}{}", fit(&self.name(), width))
    }

    /// The name in a chat message, translated where the item has no name of its own.
    pub fn component(&self) -> Component {
        match &self.custom_name {
            Some(name) => Component::text(name).italic(),
            None => self.kind(),
        }
    }

    /// The item type, in the reader's language.
    pub fn kind(&self) -> Component {
        match &self.translation {
            Some(key) => Component::translatable(key),
            None => Component::text(pretty(&self.key)),
        }
    }
}

/// The `id` of an item's text form.
fn snbt_id(nbt: &str) -> Option<String> {
    let at = nbt.find("id:")?;
    let rest = nbt.get(at + 3..)?.trim_start().strip_prefix('"')?;
    Some(rest.split_once('"')?.0.to_owned())
}
