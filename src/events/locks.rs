//! `LockBlock` tells before a player locks a block: nobody locks another's shop.

use std::sync::Arc;

use soulshale_plugin::event::Custom;
use soulshale_plugin::{BlockPos, Ctx, Event as _, EventKind, Result};

use super::clicks::{manages, owns};
use crate::access;
use crate::economy;
use crate::logic::lock;
use crate::logic::shop::Shop;
use crate::shops;
use crate::state::{State, find_dimension};
use crate::texts::{Tone, tell, value};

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
    let Some(world) = find_dimension(world) else {
        return Ok(());
    };
    let view = state.view(ctx, world);
    let pos = BlockPos { x, y, z };
    let found = view.shops_touching(pos);
    if let Some(other) = found.iter().find(|f| !manages(f, player)) {
        e.cancel();
        // LockBlock does not say why it gave up.
        let settings = state.settings();
        let owner = value(&settings, shops::owner_name(&settings, &other.shop));
        tell(&settings, player, Tone::Bad, "protect.break", [owner]);
        return Ok(());
    }
    access::note_claim(state, &view, pos, player)?;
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
