//! What the item line of a new sign names.

use soulshale_plugin::{BlockPos, ItemStack};

use super::{Check, Refusal};
use crate::inventory::Contents;
use crate::item::Item;
use crate::logic::chest::Offset;
use crate::logic::item_names::{Found, find, pretty};
use crate::logic::sign::AUTOFILL;
use crate::state::State;
use crate::world::{View, add};

/// The item of the line. `?` takes the first one in the chest; `None` while the chest is empty.
pub fn item(
    state: &State,
    view: &View<'_>,
    sign: BlockPos,
    container: Option<Offset>,
    line: &str,
) -> Check<Option<Item>> {
    let item = if line == AUTOFILL {
        let Some(offset) = container else {
            return Ok(Ok(None));
        };
        let chest = Contents::block(view.ctx, view.world, add(sign, offset))?;
        chest.first().map(Item::of).transpose()?
    } else {
        let keys = state.item_keys();
        match find(line, &keys) {
            Found::One(key) => Some(Item::of(&ItemStack::of(key, 1)?)?),
            Found::Several(some) => {
                let names: Vec<String> = some.iter().map(|k| pretty(k)).collect();
                return Ok(Err(Refusal::with(
                    "create.ambiguous_item",
                    names.join(", "),
                )));
            }
            Found::None => return Ok(Err(Refusal::with("create.unknown_item", line))),
        }
    };
    let blocked = &state.settings().shops.blocked_items;
    Ok(match item {
        Some(item) if blocked.contains(&item.key) => Err(Refusal::new("create.blocked_item")),
        item => Ok(item),
    })
}
