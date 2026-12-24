//! What the item line of a new sign names.

use soulshale_plugin::{BlockPos, ItemStack};

use super::{Check, Refusal};
use crate::inventory::Contents;
use crate::item::Item;
use crate::logic::block;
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
    if let Some(offset) = container
        && let Err(refusal) = fits(view, add(sign, offset), item.as_ref())?
    {
        return Ok(Err(refusal));
    }
    if item
        .as_ref()
        .is_some_and(|i| state.settings().blocked(&i.key))
    {
        return Ok(Err(Refusal::new("create.blocked_item")));
    }
    Ok(Ok(item))
}

/// Whether the container can hold the item: no shulker box goes into a shulker box.
pub fn fits(view: &View<'_>, container: BlockPos, item: Option<&Item>) -> Check<()> {
    let key = view.block(container).key.clone();
    Ok(if item.is_some_and(|item| block::nests(&key, &item.key)) {
        Err(Refusal::new("trade.no_nesting"))
    } else {
        Ok(())
    })
}
