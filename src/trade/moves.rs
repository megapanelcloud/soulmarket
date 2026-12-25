//! Money, the journal and the items of a trade, in the order that a crash cannot break.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use soulshale_plugin::{DataHolder, Result};

use super::{MARK, Trade, changes, commit, feedback};
use crate::config::Settings;
use crate::economy::{self, Failure};
use crate::logic::journal::{Line, Move, Open};
use crate::logic::money::{self, Cents};
use crate::logic::shop::Owner;
use crate::logic::trade::Side;
use crate::permissions as node;
use crate::state::{State, lock};
use crate::texts::{Tone, tell};
use crate::world::View;

/// The money of a trade and the tax in it.
pub struct Payment {
    pub moves: Vec<Move>,
    pub tax: Cents,
    /// Which of the moves takes the tax.
    tax_at: Option<usize>,
}

/// Who pays whom. The receiver's share is smaller by the tax, which goes to the account of the
/// config or nowhere.
fn payment(settings: &Settings, trade: &Trade<'_>) -> Payment {
    let client = Some(economy::id(trade.client));
    let owner = trade.found.shop.owner_id().map(str::to_owned);
    let admin = trade.found.shop.owner == Owner::Admin;
    let percent = if admin {
        settings.tax.admin_percent
    } else {
        settings.tax.percent
    };
    let exempt = node::has(trade.client, node::NOTAX);
    let points = if exempt {
        0
    } else {
        money::basis_points(percent)
    };
    let tax = money::share(trade.total, points, economy::step());
    let collector = (tax > 0).then(|| tax_account(settings)).flatten();
    let (payer, payee) = match trade.side {
        Side::Buy => (client, owner),
        Side::Sell => (owner, client),
    };
    let movement = |from: &Option<String>, to: &Option<String>, cents| Move {
        from: from.clone(),
        to: to.clone(),
        cents,
    };
    let mut moves = Vec::new();
    let net = trade.total - tax;
    if net > 0 && (payer.is_some() || payee.is_some()) {
        moves.push(movement(&payer, &payee, net));
    }
    let mut tax_at = None;
    // The tax is the payer's money too; from nobody, only a collector gets it.
    if tax > 0 && (payer.is_some() || collector.is_some()) {
        tax_at = Some(moves.len());
        moves.push(movement(&payer, &collector, tax));
    }
    Payment { moves, tax, tax_at }
}

/// The account that receives taxes and fees.
pub fn tax_account(settings: &Settings) -> Option<String> {
    let name = settings.tax.account.trim();
    if name.is_empty() {
        return None;
    }
    let found = soulshale_plugin::OfflinePlayer::find(name);
    found.ok().map(|(player, _)| economy::id(player.uuid))
}

/// The configured tax account when no player of that name is known: the money is lost.
pub fn unknown_tax_account(settings: &Settings) -> Option<&str> {
    let name = settings.tax.account.trim();
    (!name.is_empty() && tax_account(settings).is_none()).then_some(name)
}

pub fn warn_unknown_tax_account(settings: &Settings) {
    if let Some(name) = unknown_tax_account(settings) {
        soulshale_plugin::warn!(
            "tax.account: no player called {name} has been on this server; taxes and fees are \
             gone until there is one"
        );
    }
}

/// Why the money did not move, as the key of a message.
fn refusal(side: Side, at: usize, why: Failure) -> &'static str {
    match (why, side) {
        (Failure::Poor, Side::Buy) => "trade.no_money",
        (Failure::Poor, Side::Sell) if at == 0 => "trade.owner_no_money",
        (Failure::Full, Side::Buy) => "trade.owner_full_account",
        (Failure::Full, Side::Sell) => "trade.your_account_full",
        _ => "trade.failed",
    }
}

/// The tax account may hold no more: not the shop's fault, and only the operator can help. The
/// log says it once.
pub fn tax_account_full(state: &State) -> &'static str {
    if !state.told_tax_full.swap(true, Ordering::SeqCst) {
        soulshale_plugin::warn!(
            "tax.account cannot receive more money: taxed trades and fees fail until it can. \
             Take money from that account or set another one."
        );
    }
    "trade.tax_full"
}

/// Takes back the money `moved` for a trade that did not happen; `false` when some of it is
/// still to come.
fn roll_back(state: &State, note: &Open, moved: &[Move]) -> bool {
    let (deposits, paid): (Vec<Move>, Vec<Move>) =
        moved.iter().cloned().partition(|m| m.from.is_none());
    // Money from nobody is not paid to anyone and goes at once: written down, it would be taken
    // again after a kill that the economy plugin already dropped it with.
    economy::undo(&deposits);
    if paid.is_empty() {
        state.store.record(Line::Done(note.number));
        return true;
    }
    let back = paid.iter().rev().map(Move::reversed).collect();
    commit::keep(state, note.due(back));
    commit::give_back(state);
    !lock(&state.owed)
        .iter()
        .any(|due| due.number == note.number)
}

/// Moves the items, as the inventories are now: paying calls the economy plugin, during which
/// another plugin may have given or taken some. `false`: they no longer allow the trade, and
/// nothing was written.
fn move_items(view: &View<'_>, trade: &mut Trade<'_>, number: i64) -> Result<bool> {
    let ctx = view.ctx;
    trade.bag = trade.bag.reread(ctx)?;
    if let Some(chest) = &mut trade.chest {
        *chest = chest.reread(ctx)?;
    }
    let Some((chest_changes, bag_changes)) = changes(trade) else {
        return Ok(false);
    };
    let write = || -> Result<()> {
        if let (Some(chest), Some(changes)) = (&trade.chest, &chest_changes) {
            chest.write(ctx, &trade.item, changes)?;
        }
        trade.bag.write(ctx, &trade.item, &bag_changes)?;
        ctx.entity(trade.client).put_data(MARK, number)
    };
    if let Err(e) = write() {
        trade.bag.restore(ctx, &bag_changes);
        if let (Some(chest), Some(changes)) = (&trade.chest, &chest_changes) {
            chest.restore(ctx, changes);
        }
        return Err(e);
    }
    Ok(true)
}

pub(super) fn carry_out(
    state: &Arc<State>,
    view: &View<'_>,
    settings: &Settings,
    mut trade: Trade<'_>,
) -> Result<()> {
    let payment = payment(settings, &trade);
    let number = state.store.next_number();
    let mut note = Open {
        number,
        client: economy::id(trade.client),
        moves: payment.moves.clone(),
        before: 0,
        paid: false,
        refund: false,
        undone: false,
    };
    let payer = note.payer().and_then(economy::uuid);
    note.before = payer.map_or(0, economy::balance);
    // Noted before the money moves, so a killed server leaves no payment without a record.
    if state.store.note(&Line::Open(note.clone())).is_err() {
        let (found, client) = (trade.found, trade.client);
        feedback::refused(state, view, settings, found, client, "error.journal");
        return Ok(());
    }
    if let Err((at, why)) = economy::apply_all(&payment.moves) {
        let back = roll_back(state, &note, payment.moves.get(..at).unwrap_or_default());
        let key = if why == Failure::Full && payment.tax_at == Some(at) {
            tax_account_full(state)
        } else {
            refusal(trade.side, at, why)
        };
        feedback::refused(state, view, settings, trade.found, trade.client, key);
        if !back {
            tell(settings, trade.client, Tone::Bad, "trade.refund_later", []);
        }
        return Ok(());
    }
    state.store.record(Line::Paid(number));
    let moved = move_items(view, &mut trade, number);
    if !matches!(moved, Ok(true)) {
        let key = if roll_back(state, &note, &payment.moves) {
            "trade.failed"
        } else {
            "trade.refund_later"
        };
        tell(settings, trade.client, Tone::Bad, key, []);
        return moved.map(drop);
    }
    commit::save(state, view, trade.client, number, &payment.moves)?;
    feedback::done(state, view, settings, &trade, &payment);
    Ok(())
}
