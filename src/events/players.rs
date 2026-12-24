//! Players who join, and entities of a chunk that loads.

use std::sync::Arc;

use soulshale_plugin::event::ChunkEntitiesEvent;
use soulshale_plugin::{Ctx, Owner, Result, Uuid, scheduler};

use crate::display;
use crate::notices;
use crate::state::{State, lock};
use crate::trade;

/// Ticks after a join until the player reads the chat.
const SETTLED: u64 = 40;

pub fn on_join(state: &Arc<State>, player: Uuid) -> Result<()> {
    let waiting = !lock(&state.owed).is_empty();
    let state = Arc::clone(state);
    scheduler::run_on(Owner::Global, SETTLED, move |_| {
        if waiting {
            trade::give_back(&state);
        }
        notices::welcome_back(&state, player);
        Ok(())
    })?;
    Ok(())
}

/// Takes away shown items whose shop went while their chunk was not loaded.
pub fn on_entities(
    state: &Arc<State>,
    ctx: &Ctx<'_>,
    e: &mut ChunkEntitiesEvent<'_>,
) -> Result<()> {
    let view = state.view(ctx, e.world());
    for &entity in e.entities() {
        if let Err(err) = display::check(&view, entity) {
            soulshale_plugin::debug!("a shown item cannot be checked: {err}");
        }
    }
    Ok(())
}
