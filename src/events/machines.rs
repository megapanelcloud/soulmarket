//! What is no player: explosions, pistons, fire, mobs and hoppers leave shops alone.

use std::sync::Arc;

use soulshale_plugin::event::{
    BlockChangeEvent, ChangeBlockEvent, ExplodeEvent, ItemMoveEvent, PistonEvent,
};
use soulshale_plugin::{BlockPos, Ctx, Event as _, Player, Result, WorldHandle};

use crate::state::State;
use crate::world::{add, holds};

fn protected(state: &State, ctx: &Ctx<'_>, world: WorldHandle, pos: BlockPos) -> bool {
    !state.view(ctx, world).shops_touching(pos).is_empty()
}

pub fn on_explode(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut ExplodeEvent<'_>) -> Result<()> {
    let world = e.world();
    let kept: Vec<usize> = e
        .blocks()
        .iter()
        .enumerate()
        .filter(|&(_, &pos)| protected(state, ctx, world, pos))
        .map(|(i, _)| i)
        .collect();
    let destroy = e.destroy();
    for i in kept {
        if let Some(flag) = destroy.get_mut(i) {
            *flag = 0;
        }
    }
    Ok(())
}

pub fn on_piston(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut PistonEvent<'_>) -> Result<()> {
    let world = e.world();
    let hit = e
        .moved()
        .iter()
        .chain(e.broken())
        .any(|&pos| protected(state, ctx, world, pos));
    if hit {
        e.cancel();
    }
    Ok(())
}

pub fn on_burn(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut BlockChangeEvent<'_>) -> Result<()> {
    if protected(state, ctx, e.world(), e.pos()) {
        e.cancel();
    }
    Ok(())
}

pub fn on_change_block(
    state: &Arc<State>,
    ctx: &Ctx<'_>,
    e: &mut ChangeBlockEvent<'_>,
) -> Result<()> {
    // What a player changes is up to the break and place handlers.
    if Player::new(e.entity()).name().is_err() && protected(state, ctx, e.world(), e.pos()) {
        e.cancel();
    }
    Ok(())
}

/// Hoppers and hopper minecarts may fill a shop's container, not empty it.
pub fn on_move_item(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut ItemMoveEvent<'_>) -> Result<()> {
    let settings = state.settings();
    if settings.protection.hoppers_take {
        return Ok(());
    }
    let from = e.from();
    #[expect(clippy::cast_possible_truncation, reason = "a block of the world")]
    let pos = BlockPos {
        x: from.x.floor() as i32,
        y: from.y.floor() as i32,
        z: from.z.floor() as i32,
    };
    let view = state.view(ctx, e.world());
    if !settings.is_container(&view.block(pos).key) {
        return Ok(());
    }
    let halves = view.halves(pos);
    let shop = view.shops_touching(pos).into_iter().any(|f| {
        f.shop
            .container
            .is_some_and(|o| holds(&halves, add(f.pos, o)))
    });
    if shop {
        e.cancel();
    }
    Ok(())
}
