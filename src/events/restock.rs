//! A chest may have been filled or emptied, by hand or by a hopper: its shop signs say so.

use std::sync::Arc;

use soulshale_plugin::abi::events::menu_flag;
use soulshale_plugin::event::MenuEvent;
use soulshale_plugin::{BlockPos, Ctx, Owner, Player, Result, WorldHandle, scheduler};

use crate::item::Item;
use crate::shops;
use crate::state::{State, lock, world_key};

pub fn on_close(state: &Arc<State>, e: &MenuEvent<'_>) -> Result<()> {
    if !e.has_pos() || e.flags() & menu_flag::PLUGIN != 0 {
        return Ok(());
    }
    // A player who left has no world any more; the next trade writes the sign.
    let Ok(info) = Player::new(e.player()).info() else {
        return Ok(());
    };
    let (state, world, pos) = (Arc::clone(state), info.world, e.pos());
    scheduler::run_on(Owner::of_block(world, pos), 1, move |ctx| {
        write_signs(&state, ctx, world, pos)
    })?;
    Ok(())
}

/// Writes the signs of a shop chest hoppers work on: once a second at most.
pub fn later(state: &Arc<State>, world: WorldHandle, pos: BlockPos) -> Result<()> {
    let Some(key) = world_key(world) else {
        return Ok(());
    };
    let key = (key, pos.x, pos.y, pos.z);
    if !lock(&state.refreshing).insert(key.clone()) {
        return Ok(());
    }
    let state = Arc::clone(state);
    scheduler::run_on(Owner::of_block(world, pos), 20, move |ctx| {
        lock(&state.refreshing).remove(&key);
        write_signs(&state, ctx, world, pos)
    })?;
    Ok(())
}

fn write_signs(state: &State, ctx: &Ctx<'_>, world: WorldHandle, pos: BlockPos) -> Result<()> {
    let view = state.view(ctx, world);
    if !state.settings().is_container(&view.block(pos).key) {
        return Ok(());
    }
    for found in view.shops_touching(pos) {
        if let Some(data) = &found.shop.item {
            let item = Item::parse(data)?;
            shops::write_sign(state, &view, found.pos, &found.shop, Some(&item))?;
        }
    }
    Ok(())
}
