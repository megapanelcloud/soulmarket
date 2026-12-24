//! `LockBlock` tells before a player locks a block: nobody locks another's shop.

use std::sync::Arc;

use soulshale_plugin::event::Custom;
use soulshale_plugin::{BlockPos, Ctx, Event as _, EventKind, Result, World};

use super::clicks::{manages, owns};
use crate::economy;
use crate::logic::lock;
use crate::logic::shop::Shop;
use crate::shops;
use crate::state::State;

pub fn on_protect(
    state: &Arc<State>,
    ctx: &Ctx<'_>,
    e: &mut <Custom as EventKind>::Event<'_>,
) -> Result<()> {
    let Some((player, (x, y, z), world)) = std::str::from_utf8(e.data()).ok().and_then(lock::read)
    else {
        return Ok(());
    };
    let Some(player) = economy::uuid(&player) else {
        return Ok(());
    };
    let World(world) = World::find(world)?;
    let view = state.view(ctx, world);
    let found = view.shops_touching(BlockPos { x, y, z });
    if found.iter().any(|f| !manages(f, player)) {
        e.cancel();
        return Ok(());
    }
    // The owner's own lock: remembered for when they are away.
    for f in found.iter().filter(|f| owns(f, player) && !f.shop.locked) {
        let shop = Shop {
            locked: true,
            ..f.shop.clone()
        };
        shops::save(&view, f.pos, &shop)?;
    }
    Ok(())
}
