//! Breaking and placing around shops.

use std::sync::Arc;

use soulshale_plugin::event::PlayerBlockEvent;
use soulshale_plugin::{
    BlockPos, BlockState, Ctx, Event as _, Owner, Result, Uuid, WorldHandle, scheduler,
};

use super::clicks::{lock_owner, manages, owns};
use super::reconnect;
use crate::config::Settings;
use crate::display;
use crate::notices;
use crate::shops;
use crate::state::State;
use crate::texts::{Tone, tell, value};
use crate::world::{Found, add, same};

pub fn on_break(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut PlayerBlockEvent<'_>) -> Result<()> {
    let view = state.view(ctx, e.world());
    let pos = e.pos();
    let found = view.shops_touching(pos);
    if found.is_empty() {
        return Ok(());
    }
    let player = e.player();
    let mut touched = Vec::with_capacity(found.len());
    for shop in found {
        let may = manages(&shop, player);
        // The owner of the lock takes the chest back, whoever's shop is on it.
        let takes_back = !may && lock_owner(state, &view, &shop, player)?;
        if !may && !takes_back {
            e.cancel();
            let settings = state.settings();
            let owner = value(&settings, shops::owner_name(&settings, &shop.shop));
            tell(&settings, player, Tone::Bad, "protect.break", [owner]);
            return Ok(());
        }
        touched.push((shop, takes_back));
    }
    look_again_later(state, e.world(), pos, player, touched)
}

/// Once the block is gone: which shops went with it, and which only lost a part.
fn look_again_later(
    state: &Arc<State>,
    world: WorldHandle,
    pos: BlockPos,
    player: Uuid,
    found: Vec<(Found, bool)>,
) -> Result<()> {
    let state = Arc::clone(state);
    scheduler::run_on(Owner::of_block(world, pos), 1, move |ctx| {
        for (shop, takes_back) in &found {
            look_again(&state, ctx, world, shop, pos, player, *takes_back)?;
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
    broken: BlockPos,
    player: Uuid,
    takes_back: bool,
) -> Result<()> {
    let view = state.view(ctx, world);
    let settings = state.settings();
    let Some(mut found) = view.shop_at(before.pos) else {
        // The data went with the sign.
        if view.block(before.pos).sign.is_none() {
            let own = owns(before, player);
            shops::gone(state, &view, before.pos, &before.shop, player, own);
            if takes_back {
                notices::taken_back(state, &before.shop, before.pos);
            }
            if own {
                tell(&settings, player, Tone::Plain, "shop.removed", []);
            } else {
                let owner = value(&settings, shops::owner_name(&settings, &before.shop));
                tell(
                    &settings,
                    player,
                    Tone::Plain,
                    "shop.removed_other",
                    [owner],
                );
            }
        }
        return Ok(());
    };
    let Some(offset) = found.shop.container else {
        return Ok(());
    };
    if settings.is_container(&view.block(add(found.pos, offset)).key) {
        return Ok(());
    }
    if takes_back && before.container().is_some_and(|c| same(c, broken)) {
        shops::end(state, &view, found.pos, &found.shop, player)?;
        notices::taken_back(state, &found.shop, found.pos);
        let owner = value(&settings, shops::owner_name(&settings, &found.shop));
        tell(
            &settings,
            player,
            Tone::Plain,
            "shop.removed_other",
            [owner],
        );
        return Ok(());
    }
    // Its container is gone. The shop keeps its place: moving on to a neighbouring container
    // would sell what may be somebody else's.
    display::remove(&view, &found.shop);
    found.shop.display = None;
    shops::save(&view, found.pos, &found.shop)?;
    if before.container().is_some_and(|c| same(c, broken)) {
        tell_lost(&settings, player, &found);
    }
    Ok(())
}

fn tell_lost(settings: &Settings, player: Uuid, shop: &Found) {
    if owns(shop, player) {
        tell(settings, player, Tone::Plain, "shop.lost_chest", []);
    } else {
        let owner = value(settings, shops::owner_name(settings, &shop.shop));
        tell(
            settings,
            player,
            Tone::Plain,
            "shop.lost_chest_other",
            [owner],
        );
    }
}

/// A chest put next to a shop chest would make one inventory with it, and one put where a
/// shop's container was would be sold from.
pub fn on_place(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut PlayerBlockEvent<'_>) -> Result<()> {
    let view = state.view(ctx, e.world());
    let block = view.blocks.of(BlockState(e.state()));
    let settings = state.settings();
    let (pos, player) = (e.pos(), e.player());
    if settings.is_container(&block.key)
        && let Some(shop) = view
            .shops_touching(pos)
            .iter()
            .find(|f| !manages(f, player) && f.container().is_some_and(|c| same(c, pos)))
    {
        e.cancel();
        let owner = value(&settings, shops::owner_name(&settings, &shop.shop));
        tell(&settings, player, Tone::Bad, "protect.spot", [owner]);
        return Ok(());
    }
    if let Some(offset) = block.partner
        && view.block(add(pos, offset)).key == block.key
        && view
            .shops_touching(add(pos, offset))
            .iter()
            .any(|f| !manages(f, player))
    {
        e.cancel();
        tell(&settings, player, Tone::Bad, "protect.merge", []);
        return Ok(());
    }
    if settings.is_container(&block.key) {
        // It may have joined a shop's chest.
        state.seen.forget();
        let waiting = reconnect::waiting(&view, pos, player);
        if !waiting.is_empty() {
            reconnect::later(state, e.world(), pos, player, waiting)?;
        }
    }
    Ok(())
}
