//! Money, the journal and the items of a trade, in the order that a crash cannot break.

use std::sync::Arc;

use soulshale_plugin::{DataHolder, Result};

use super::{MARK, Trade, changes, commit, feedback};
use crate::config::Settings;
use crate::economy::{self, Failure};
use crate::logic::journal::{Line, Move, Open};
use crate::logic::money::{self, Cents};
use crate::logic::shop::Owner;
use crate::logic::trade::Side;
use crate::permissions as node;
use crate::state::State;
use crate::texts::{Tone, tell};
use crate::world::View;

/// The money of a trade and the tax in it.
pub struct Payment {
    pub moves: Vec<Move>,
    pub tax: Cents,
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
    if payer.is_some() || payee.is_some() {
        moves.push(movement(&payer, &payee, net));
    }
    // The tax is the payer's money too; from nobody, only a collector gets it.
    if tax > 0 && (payer.is_some() || collector.is_some()) {
        moves.push(movement(&payer, &collector, tax));
    }
    moves.retain(|m| m.cents > 0 && (m.from.is_some() || m.to.is_some()));
    Payment { moves, tax }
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

pub(super) fn carry_out(
    state: &Arc<State>,
    view: &View<'_>,
    settings: &Settings,
    trade: Trade<'_>,
) -> Result<()> {
    let Some((chest_changes, bag_changes)) = changes(&trade) else {
        tell(settings, trade.client, Tone::Bad, "trade.failed", []);
        return Ok(());
    };
    let payment = payment(settings, &trade);
    let number = state.store.next_number();
    let mut note = Open {
        number,
        client: economy::id(trade.client),
        moves: payment.moves.clone(),
        before: 0,
        paid: false,
        refund: false,
    };
    let payer = note.payer().and_then(economy::uuid);
    note.before = payer.map_or(0, economy::balance);
    // Noted before the money moves, so a killed server leaves no payment without a record.
    if let Err(e) = state.store.note(&Line::Open(note)) {
        tell(settings, trade.client, Tone::Bad, "trade.failed", []);
        soulshale_plugin::error!("the journal cannot be written, nothing is traded: {e}");
        return Ok(());
    }
    if let Err((at, why)) = economy::apply_all(&payment.moves) {
        state.store.done(number);
        let key = refusal(trade.side, at, why);
        feedback::refused(state, view, settings, trade.found, trade.client, key);
        return Ok(());
    }
    if let Err(e) = state.store.note(&Line::Paid(number)) {
        soulshale_plugin::error!("trade {number} could not be confirmed in the journal: {e}");
    }
    let ctx = view.ctx;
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
        economy::undo(&payment.moves);
        state.store.done(number);
        tell(settings, trade.client, Tone::Bad, "trade.failed", []);
        return Err(e);
    }
    commit::save(state, view, trade.client, number, &payment.moves)?;
    feedback::done(state, view, settings, &trade, &payment);
    Ok(())
}
