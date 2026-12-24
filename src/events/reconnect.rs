//! A shop keeps the place of a container that is gone. When its owner puts one there again,
//! it is theirs to sell from once more.

use std::sync::Arc;

use soulshale_plugin::{BlockPos, Ctx, Owner, Result, Uuid, WorldHandle, scheduler};

use super::clicks::owns;
use super::create;
use crate::item::Item;
use crate::logic::chest::AROUND;
use crate::state::State;
use crate::world::{Found, add, same};

/// Looks, once a container stands at a place, for the player's shops that wait for one there.
pub fn later(
    state: &Arc<State>,
    world: WorldHandle,
    pos: BlockPos,
    player: Uuid,
    found: Vec<Found>,
) -> Result<()> {
    let state = Arc::clone(state);
    scheduler::run_on(Owner::of_block(world, pos), 1, move |ctx| {
        for shop in &found {
            reconnect(&state, ctx, world, shop.pos, pos, player)?;
        }
        Ok(())
    })?;
    Ok(())
}

/// The player's own shops whose container belongs at a place.
pub fn waiting(view: &crate::world::View<'_>, pos: BlockPos, player: Uuid) -> Vec<Found> {
    AROUND
        .iter()
        .filter_map(|&offset| view.shop_at(add(pos, offset)))
        .filter(|f| owns(f, player) && f.container().is_some_and(|c| same(c, pos)))
        .collect()
}

fn reconnect(
    state: &State,
    ctx: &Ctx<'_>,
    world: WorldHandle,
    sign: BlockPos,
    container: BlockPos,
    player: Uuid,
) -> Result<()> {
    let view = state.view(ctx, world);
    let is_container = state.settings().is_container(&view.block(container).key);
    let Some(found) = view.shop_at(sign).filter(|_| is_container) else {
        return Ok(());
    };
    let item = found.shop.item.as_deref().map(Item::parse).transpose()?;
    create::reconnect(state, &view, player, found, item)
}
