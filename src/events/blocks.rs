//! Breaking and placing around shops.

use std::sync::Arc;

use soulshale_plugin::event::PlayerBlockEvent;
use soulshale_plugin::{
    BlockPos, BlockState, Ctx, Event as _, Owner, Result, Uuid, WorldHandle, scheduler,
};

use super::clicks::{manages, owns};
use crate::display;
use crate::shops;
use crate::state::State;
use crate::texts::{Tone, tell, value};
use crate::world::{Found, add};

pub fn on_break(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut PlayerBlockEvent<'_>) -> Result<()> {
    let view = state.view(ctx, e.world());
    let pos = e.pos();
    let found = view.shops_touching(pos);
    if found.is_empty() {
        return Ok(());
    }
    let player = e.player();
    if let Some(other) = found.iter().find(|f| !manages(f, player)) {
        e.cancel();
        let settings = state.settings();
        let owner = value(&settings, shops::owner_name(&settings, &other.shop));
        tell(&settings, player, Tone::Bad, "protect.break", [owner]);
        return Ok(());
    }
    look_again_later(state, e.world(), pos, player, found)
}

/// Once the block is gone: which shops went with it, and which only lost a part.
fn look_again_later(
    state: &Arc<State>,
    world: WorldHandle,
    pos: BlockPos,
    player: Uuid,
    found: Vec<Found>,
) -> Result<()> {
    let state = Arc::clone(state);
    scheduler::run_on(Owner::of_block(world, pos), 1, move |ctx| {
        for shop in &found {
            look_again(&state, ctx, world, shop, player)?;
        }
        Ok(())
    })?;
    Ok(())
}

fn look_again(
    state: &State,
    ctx: &Ctx<'_>,
    world: WorldHandle,
    before: &Found,
    player: Uuid,
) -> Result<()> {
    let view = state.view(ctx, world);
    let settings = state.settings();
    let Some(mut found) = view.shop_at(before.pos) else {
        // The data went with the sign.
        if view.block(before.pos).sign.is_none() {
            shops::gone(state, &view, before.pos, &before.shop, owns(before, player));
            tell(&settings, player, Tone::Plain, "shop.removed", []);
        }
        return Ok(());
    };
    let Some(offset) = found.shop.container else {
        return Ok(());
    };
    if settings.is_container(&view.block(add(found.pos, offset)).key) {
        return Ok(());
    }
    // Its container is gone: the other half or a neighbour takes over.
    display::remove(&view, &found.shop);
    found.shop.display = None;
    found.shop.container =
        view.find_container(found.pos, found.sign, |key| settings.is_container(key));
    shops::save(&view, found.pos, &found.shop)?;
    Ok(())
}

/// A chest put next to a shop chest would make one inventory with it.
pub fn on_place(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut PlayerBlockEvent<'_>) -> Result<()> {
    let view = state.view(ctx, e.world());
    let block = view.blocks.of(BlockState(e.state()));
    let Some(offset) = block.partner else {
        return Ok(());
    };
    let other = add(e.pos(), offset);
    if view.block(other).key != block.key {
        return Ok(());
    }
    let player = e.player();
    if view
        .shops_touching(other)
        .iter()
        .any(|f| !manages(f, player))
    {
        e.cancel();
        let settings = state.settings();
        tell(&settings, player, Tone::Bad, "protect.merge", []);
    }
    Ok(())
}
