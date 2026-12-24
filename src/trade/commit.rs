//! Getting the items of a trade onto the disk, and undoing trades that did not get there.

use std::sync::Arc;

use soulshale_plugin::nbt::{Compound, Nbt};
use soulshale_plugin::{Ctx, ErrorCode, OfflinePlayer, Owner, Result, Uuid, raw, scheduler};

use crate::economy;
use crate::logic::journal::{self, Line, Move, Open};
use crate::logic::money::Cents;
use crate::state::{State, lock};
use crate::texts::{self, Tone};
use crate::world::View;

/// The number of a player's last trade, saved with the inventory.
pub const MARK: &str = "soulmarket:trade";

/// Ticks until an economy that saves money with the player has done so.
const LATER: u64 = 5;

/// Saves the player, which the server does together with the chest when items moved. Money paid
/// out of nothing may be held back by the economy plugin until the player is saved with its
/// number on them; a save before it put that number there would lose the money on a crash, so
/// the economy plugin goes first then.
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

/// The money to give back for a trade of the last run; `None`: it cannot be told yet.
fn decide(trade: &Open) -> Option<Vec<Move>> {
    if trade.refund {
        return Some(trade.moves.clone());
    }
    let client = economy::uuid(&trade.client)?;
    // An online player at this point means the plugin was reloaded: the server has the items.
    if matches!(OfflinePlayer::of(client).online(), Ok(Some(_))) {
        return Some(Vec::new());
    }
    match saved_mark(client) {
        Ok(mark) if journal::committed(trade, mark) => Some(Vec::new()),
        Ok(_) if trade.paid || trade.payer().is_none() => Some(journal::undo(trade, 0)),
        Ok(_) => {
            let payer = trade.payer().and_then(economy::uuid)?;
            let balance = economy::known_balance(payer)?;
            Some(journal::undo(trade, balance))
        }
        Err(e) => {
            soulshale_plugin::warn!("trade {} cannot be checked: {e}", trade.number);
            None
        }
    }
}

/// Settles the trades the last run left open, once the server has read its players.
pub fn recover(state: &State) {
    let open = std::mem::take(&mut *lock(&state.open));
    for trade in &open {
        match decide(trade) {
            Some(moves) if moves.is_empty() => state.store.done(trade.number),
            Some(moves) => lock(&state.owed).push((trade.clone(), moves)),
            None => {}
        }
    }
    give_back(state);
}

/// Keeps a fee the economy did not take back now, to be tried again when a player joins.
pub fn owe(state: &State, player: String, cents: Cents) {
    let movement = Move {
        from: None,
        to: Some(player.clone()),
        cents,
    };
    let due = Open {
        number: state.store.next_number(),
        client: player,
        moves: vec![movement.clone()],
        before: 0,
        paid: true,
        refund: true,
    };
    soulshale_plugin::warn!("a fee cannot be given back yet, it is kept: {movement:?}");
    if let Err(e) = state.store.note(&Line::Open(due.clone())) {
        soulshale_plugin::error!("the fee could not be noted in the journal: {e}");
    }
    lock(&state.owed).push((due, vec![movement]));
}

/// Returns the money of trades that did not happen, and fees still due. What the economy cannot
/// do now is tried again when a player joins.
pub fn give_back(state: &State) {
    if !economy::available() {
        return;
    }
    let owed = std::mem::take(&mut *lock(&state.owed));
    for (trade, moves) in owed {
        // Closed before the money goes back: a server killed in between must not pay it twice.
        state.store.done(trade.number);
        let mut returned = 0;
        for movement in &moves {
            if let Err(why) = economy::apply(movement) {
                let kept = if returned == 0 { "kept" } else { "lost" };
                soulshale_plugin::warn!(
                    "money of note {} cannot be given back and is {kept} ({why:?}): {movement:?}",
                    trade.number
                );
                break;
            }
            returned += 1;
            report(state, &trade, movement);
        }
        if returned == 0 {
            // Nothing moved: open again, for the next try.
            if let Err(e) = state.store.note(&Line::Open(trade.clone())) {
                soulshale_plugin::error!("note {} could not be kept open: {e}", trade.number);
            }
            lock(&state.owed).push((trade, moves));
        }
    }
}

/// Says that money went back: to the log, and for a fee to its player.
fn report(state: &State, trade: &Open, movement: &Move) {
    if !trade.refund {
        soulshale_plugin::info!(
            "trade {} was not saved before the server stopped, its money went back: {movement:?}",
            trade.number
        );
        return;
    }
    soulshale_plugin::info!("a fee that was due has been given back: {movement:?}");
    if let Some(player) = economy::uuid(&trade.client) {
        let settings = state.settings();
        let amount = texts::value(&settings, economy::format(movement.cents));
        texts::tell(&settings, player, Tone::Good, "shop.refunded", [amount]);
    }
}
