//! Getting the items of a trade onto the disk, and undoing trades that did not get there.

use std::sync::Arc;

use soulshale_plugin::{Ctx, ErrorCode, OfflinePlayer, Owner, Result, Uuid, raw, scheduler};

use super::confirm;
use crate::economy;
use crate::logic::journal::{self, Line, Move, Open};
use crate::logic::refund::{self, Stopped};
use crate::state::{State, lock};
use crate::texts::{self, Tone};
use crate::world::View;

/// The number of a player's last trade, saved with the inventory.
pub const MARK: &str = "soulmarket:trade";

/// Ticks until an economy that saves money with the player has done so.
const LATER: u64 = 5;

/// Saves the player, which the server does together with the chest when items moved. The trade
/// stays open until that save is on disk. Money paid out of nothing may be held back by the
/// economy plugin until the player is saved with its number on them; a save before it put that
/// number there would lose the money on a crash, so the economy plugin goes first then.
pub fn save(
    state: &Arc<State>,
    view: &View<'_>,
    client: Uuid,
    number: i64,
    moves: &[Move],
) -> Result<()> {
    confirm::await_disk(state, client, number);
    let deposit = moves.iter().any(|m| m.from.is_none());
    if !deposit && raw::players::save_live(view.ctx, client).is_ok() {
        return Ok(());
    }
    scheduler::run_on(Owner::World(view.world), LATER, move |ctx| {
        later(ctx, client);
        Ok(())
    })?;
    Ok(())
}

fn later(ctx: &Ctx<'_>, client: Uuid) {
    match raw::players::save_live(ctx, client) {
        // Left or gone to another world: the server saves them.
        Ok(()) => {}
        Err(e) if e.code() == ErrorCode::NotFound => {}
        Err(e) => soulshale_plugin::debug!("a trade is not saved yet: {e}"),
    }
}

/// What became of a trade the last run left open.
enum Verdict {
    /// Its items are saved, or still with the server.
    Saved(Uuid),
    /// The money to give back.
    Undo(Vec<Move>),
}

/// `None`: it cannot be told yet.
fn decide(trade: &Open, at_start: bool) -> Option<Verdict> {
    if trade.refund {
        return Some(Verdict::Undo(trade.moves.clone()));
    }
    let client = economy::uuid(&trade.client)?;
    // An online player at the start means the plugin was reloaded: the server has the items.
    if at_start && matches!(OfflinePlayer::of(client).online(), Ok(Some(_))) {
        return Some(Verdict::Saved(client));
    }
    Some(match confirm::saved_mark(client) {
        Ok(mark) if journal::committed(trade, mark) => Verdict::Saved(client),
        Ok(_) if trade.paid || trade.payer().is_none() => Verdict::Undo(journal::undo(trade, 0)),
        Ok(_) => {
            let payer = trade.payer().and_then(economy::uuid)?;
            let balance = economy::known_balance(payer)?;
            Verdict::Undo(journal::undo(trade, balance))
        }
        Err(e) => {
            soulshale_plugin::warn!("trade {} cannot be checked: {e}", trade.number);
            return None;
        }
    })
}

/// Settles the trades the last run left open, once the server has read its players.
pub fn recover(state: &Arc<State>) {
    let open = std::mem::take(&mut *lock(&state.open));
    settle(state, &open, true);
}

fn settle(state: &Arc<State>, open: &[Open], at_start: bool) {
    for trade in open {
        match decide(trade, at_start) {
            Some(Verdict::Saved(client)) => confirm::await_disk(state, client, trade.number),
            Some(Verdict::Undo(moves)) if moves.is_empty() => {
                state.store.record(Line::Done(trade.number));
            }
            Some(Verdict::Undo(moves)) => keep(state, trade.due(moves)),
            None => {}
        }
    }
    give_back(state);
}

/// Whether the journal and the accounts take writes; without them nothing is traded and no shop is made. Once it
/// does again, what waited for that is done.
pub fn ready(state: &Arc<State>) -> bool {
    if let Some(open) = state.store.read_files() {
        settle(state, &open, false);
    }
    let waited = state.store.failing();
    if state.store.writable().is_err() {
        return false;
    }
    if waited {
        state.store.save();
        give_back(state);
    }
    state.store.accounts_writable()
}

/// Money to give back: in the journal from now on, and paid by [`give_back`].
pub fn keep(state: &State, due: Open) {
    state.store.record(Line::Open(due.clone()));
    lock(&state.owed).push(due);
}

/// Keeps a fee the economy did not take back now, to be tried again when a player joins.
pub fn owe(state: &State, player: String, movement: Move) {
    soulshale_plugin::warn!("a fee cannot be given back yet, it is kept: {movement:?}");
    let due = Open {
        number: state.store.next_number(),
        client: player,
        moves: vec![movement],
        before: 0,
        paid: true,
        refund: true,
        undone: false,
    };
    keep(state, due);
}

/// Returns the money of trades that did not happen, and fees still due. What cannot be done now
/// is tried again when a player joins.
pub fn give_back(state: &State) {
    if !economy::available() {
        return;
    }
    let owed = std::mem::take(&mut *lock(&state.owed));
    for mut due in owed {
        let note = |line| state.store.note(&line).is_ok();
        let (paid, stopped) = refund::pay(&mut due, note, economy::apply);
        for movement in &paid {
            report(state, &due, movement);
        }
        match stopped {
            None => continue,
            // The store says why.
            Some(Stopped::Journal) => {}
            Some(Stopped::Refused { why, reopened }) => {
                if !reopened {
                    state.store.record(Line::Open(due.clone()));
                }
                // Once per start: it is tried again at every join.
                if lock(&state.told_owed).insert(due.number) {
                    soulshale_plugin::warn!(
                        "money of note {} cannot be given back and is kept ({why:?}): {:?}",
                        due.number,
                        due.moves
                    );
                }
            }
        }
        lock(&state.owed).push(due);
    }
}

/// Says that money went back: to the log, and for a fee to its player.
fn report(state: &State, due: &Open, movement: &Move) {
    if due.undone {
        soulshale_plugin::info!(
            "trade {} did not happen, its money went back: {movement:?}",
            due.number
        );
        return;
    }
    soulshale_plugin::info!("a fee that was due has been given back: {movement:?}");
    if let Some(player) = economy::uuid(&due.client) {
        let settings = state.settings();
        let amount = texts::value(&settings, economy::format(movement.cents));
        texts::tell(&settings, player, Tone::Good, "shop.refunded", [amount]);
    }
}
