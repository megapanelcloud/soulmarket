//! What a trade, or a refused one, shows.

use std::sync::Arc;

use soulshale_plugin::{Component, Player, Uuid, Vec3};

use super::Trade;
use super::moves::Payment;
use crate::config::Settings;
use crate::economy;
use crate::logic::shop::Owner;
use crate::logic::trade::Side;
use crate::menus;
use crate::notices;
use crate::record;
use crate::shops::{self, owner_name};
use crate::state::State;
use crate::texts::{self, Tone, sentence, tell, value};
use crate::world::{Found, View, add};

/// A sound only this player hears.
pub fn sound(settings: &Settings, view: &View<'_>, player: Uuid, name: &str, pitch: f32) {
    if !settings.feedback.sounds {
        return;
    }
    let Ok(at) = view.ctx.entity(player).location() else {
        return;
    };
    let pos = Vec3 {
        x: at.pos.x,
        y: at.pos.y + 1.0,
        z: at.pos.z,
    };
    // The players channel.
    let _ = Player::new(player).sound(name, 7, pos, 0.6, pitch);
}

/// Tells the customer why not; the owner too when it is the shop that lacks something.
pub(super) fn refused(
    state: &Arc<State>,
    view: &View<'_>,
    settings: &Settings,
    found: &Found,
    client: Uuid,
    key: &str,
) {
    tell(settings, client, Tone::Bad, key, []);
    sound(settings, view, client, "minecraft:entity.villager.no", 1.0);
    let owner = found.shop.owner_id().and_then(economy::uuid);
    if key == "trade.locked" {
        if let Some(owner) = owner {
            notices::locked_out(state, owner, found.pos);
        }
        return;
    }
    let warning = match key {
        "trade.no_stock" => "notify.empty",
        "trade.shop_full" => "notify.full",
        "trade.owner_no_money" => "notify.no_money",
        _ => return,
    };
    let Some(owner) = owner else {
        return;
    };
    let pos = found.pos;
    let at = [pos.x, pos.y, pos.z].map(|n| value(settings, n.to_string()));
    notices::warn(state, owner, &format!("{key} {pos:?}"), warning, at);
}

pub(super) fn done(
    state: &Arc<State>,
    view: &View<'_>,
    settings: &Settings,
    trade: &Trade<'_>,
    payment: &Payment,
) {
    let shop = &trade.found.shop;
    // The customer of a sale gets the price less the tax.
    let shown = match trade.side {
        Side::Buy => trade.total,
        Side::Sell => trade.total - payment.tax,
    };
    let key = match trade.side {
        Side::Buy => "trade.bought",
        Side::Sell => "trade.sold",
    };
    let mut body = sentence(
        settings,
        Tone::Good,
        key,
        [
            value(settings, trade.amount.to_string()),
            trade.item.component(),
            value(settings, owner_name(settings, shop)),
            value(settings, economy::format(shown)),
        ],
    );
    if trade.side == Side::Sell && payment.tax > 0 {
        let tax = value(settings, economy::format(payment.tax));
        body = body.append(Component::text(" ")).append(sentence(
            settings,
            Tone::Plain,
            "trade.tax",
            [tax],
        ));
    }
    texts::send(trade.client, texts::line(settings, body).into());
    let pitch = match trade.side {
        Side::Buy => 1.0,
        Side::Sell => 1.4,
    };
    sound(
        settings,
        view,
        trade.client,
        "minecraft:entity.experience_orb.pickup",
        pitch,
    );
    let deal = record::Deal {
        client: trade.client,
        side: trade.side,
        amount: trade.amount,
        item: &trade.item.key,
        total: trade.total,
        tax: payment.tax,
    };
    record::trade(state, view.world, trade.found.pos, shop, &deal);
    tell_owner(state, trade, payment);
    refresh(state, view, trade);
    if let Err(e) = menus::info::refresh(state, view.ctx, trade.found, trade.client) {
        soulshale_plugin::warn!("the shop menu could not be updated: {e}");
    }
}

fn tell_owner(state: &Arc<State>, trade: &Trade<'_>, payment: &Payment) {
    let Owner::Player { id, .. } = &trade.found.shop.owner else {
        return;
    };
    let Some(owner) = economy::uuid(id) else {
        return;
    };
    // The owner gets the price less the tax, or pays all of it.
    let cents = match trade.side {
        Side::Buy => trade.total - payment.tax,
        Side::Sell => trade.total,
    };
    state.store.update(|accounts| {
        accounts
            .entry(id.clone())
            .or_default()
            .count(trade.side, cents);
    });
    let customer = Player::new(trade.client).name().unwrap_or_default();
    let deal = notices::Batch {
        customer,
        side: trade.side,
        item: trade.item.name(),
        key: trade
            .item
            .custom_name
            .is_none()
            .then(|| trade.item.translation.clone())
            .flatten(),
        amount: trade.amount,
        cents,
    };
    notices::trade(state, owner, deal);
}

/// Shows on the sign whether there is still something to buy.
fn refresh(state: &State, view: &View<'_>, trade: &Trade<'_>) {
    let shop = &trade.found.shop;
    let Some(offset) = shop.container.filter(|_| shop.owner != Owner::Admin) else {
        return;
    };
    let written = shops::write_sign(state, view, trade.found.pos, shop, Some(&trade.item));
    if let Err(e) = written {
        let at = add(trade.found.pos, offset);
        soulshale_plugin::warn!("the sign at {at:?} could not be written: {e}");
    }
}
