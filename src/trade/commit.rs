//! Getting the items of a trade onto the disk, and undoing trades that did not get there.

use std::sync::Arc;

use soulshale_plugin::nbt::{Compound, Nbt};
use soulshale_plugin::{Ctx, ErrorCode, OfflinePlayer, Owner, Result, Uuid, raw, scheduler};

use crate::economy;
use crate::logic::journal::{self, Move, Open};
use crate::state::{State, lock};
use crate::world::View;

/// The number of a player's last trade, saved with the inventory.
pub const MARK: &str = "soulmarket:trade";

/// Ticks until an economy that saves money with the player has done so.
const LATER: u64 = 5;

/// Saves the player, which the server does together with the chest when items moved. Money paid
/// out of nothing may be held back by the economy plugin until it saved the player itself; an
/// earlier save by us would not show that, so it goes first then.
pub fn save(
    state: &Arc<State>,
    view: &View<'_>,
    client: Uuid,
    number: i64,
    moves: &[Move],
) -> Result<()> {
    let deposit = moves.iter().any(|m| m.from.is_none());
    if !deposit && raw::players::save_live(view.ctx, client).is_ok() {
        state.store.done(number);
        return Ok(());
    }
    let state = Arc::clone(state);
    let world = view.world;
    scheduler::run_on(Owner::World(world), LATER, move |ctx| {
        later(&state, ctx, client, number);
        Ok(())
    })?;
    Ok(())
}

fn later(state: &State, ctx: &Ctx<'_>, client: Uuid, number: i64) {
    match raw::players::save_live(ctx, client) {
        Ok(()) => state.store.done(number),
        // Left or gone to another world: the server saves them; the journal stays until the
        // next start reads their data.
        Err(e) if e.code() == ErrorCode::NotFound => {}
        Err(e) => soulshale_plugin::debug!("a trade is not saved yet: {e}"),
    }
}

/// The number of the last trade in a player's saved data.
fn saved_mark(player: Uuid) -> Result<Option<i64>> {
    let Some(data) = OfflinePlayer::of(player).saved_data()? else {
        return Ok(None);
    };
    let root = Compound::from_bytes(&data)?;
    Ok(match root.get("BukkitValues") {
        Some(Nbt::Compound(values)) => values.get(MARK).and_then(Nbt::as_i64),
        _ => None,
    })
}

/// Takes back the money of a trade whose items were never saved. `false`: not decided yet.
fn settle(state: &State, trade: &Open) -> bool {
    let Some(client) = economy::uuid(&trade.client) else {
        return true;
    };
    // While the player is online their file may be older than what they hold.
    if matches!(OfflinePlayer::of(client).online(), Ok(Some(_))) {
        return false;
    }
    let mark = match saved_mark(client) {
        Ok(mark) => mark,
        Err(e) => {
            soulshale_plugin::warn!("trade {} cannot be checked: {e}", trade.number);
            return false;
        }
    };
    if journal::committed(trade, mark) {
        state.store.done(trade.number);
        return true;
    }
    if !economy::available() {
        return false;
    }
    for movement in journal::undo(trade) {
        if let Err(why) = economy::apply(&movement) {
            soulshale_plugin::error!(
                "trade {} was not saved and its money cannot be given back ({why:?}): {movement:?}",
                trade.number
            );
            return false;
        }
        soulshale_plugin::info!(
            "trade {} was not saved before the server stopped, its money went back: {movement:?}",
            trade.number
        );
    }
    state.store.done(trade.number);
    true
}

/// Settles the trades the last run left open. What cannot be decided now is tried again when
/// a player joins.
pub fn recover(state: &State, open: &[Open]) {
    for trade in open {
        if !settle(state, trade) {
            lock(&state.stuck).insert(trade.number);
            soulshale_plugin::warn!("trade {} stays open in the journal", trade.number);
        }
    }
}
