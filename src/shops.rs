//! A shop's sign: its data, its text and its place in the owner's list.

use soulshale_plugin::{
    BlockPos, Component, DataHolder, Result, SignSide, Text, Uuid, WorldHandle,
};

use crate::config::Settings;
use crate::display;
use crate::economy;
use crate::item::Item;
use crate::logic::journal::Move;
use crate::logic::money::Cents;
use crate::logic::shop::{Owner, Shop};
use crate::logic::sign::{AUTOFILL, LINE_WIDTH, price_parts, price_text};
use crate::logic::stats::place;
use crate::record;
use crate::state::{State, world_key};
use crate::texts::{self, Tone};
use crate::trade;
use crate::world::{SHOP_DATA, View};

/// The owner as the sign and messages name them.
pub fn owner_name<'a>(settings: &'a Settings, shop: &'a Shop) -> &'a str {
    match &shop.owner {
        Owner::Admin => &settings.shops.admin_name,
        Owner::Player { name, .. } => name,
    }
}

fn colored(text: impl Into<String>, color: &str) -> Component {
    Component::text(text).color(texts::parse_color(color))
}

fn price_line(settings: &Settings, shop: &Shop) -> Component {
    let colors = &settings.colors;
    let prices = shop.prices();
    let space = if price_text(prices).contains(' ') {
        " "
    } else {
        ""
    };
    let (buy, sell) = price_parts(prices, space);
    let mut line = Component::text("");
    if !buy.is_empty() {
        line = line.append(colored(&buy, &colors.sign_buy));
    }
    if !buy.is_empty() && !sell.is_empty() {
        line = line.append(colored(format!("{space}:{space}"), &colors.sign_amount));
    }
    if !sell.is_empty() {
        line = line.append(colored(sell, &colors.sign_sell));
    }
    line
}

/// The four lines of a shop. `empty`: the chest has nothing to sell.
fn lines(settings: &Settings, shop: &Shop, item: Option<&Item>, empty: bool) -> [Text; 4] {
    let colors = &settings.colors;
    let owner: String = owner_name(settings, shop)
        .chars()
        .take(LINE_WIDTH)
        .collect();
    let amount = if empty {
        colored(
            texts::local(settings, "sign.empty", &[&shop.quantity.to_string()]),
            &colors.sign_sell,
        )
    } else {
        colored(shop.quantity.to_string(), &colors.sign_amount)
    };
    let name = match item {
        Some(item) => colored(item.sign_name(), &colors.sign_item),
        None => colored(AUTOFILL, &colors.sign_item).bold(),
    };
    [
        colored(owner, &colors.sign_owner),
        amount,
        price_line(settings, shop),
        name,
    ]
    .map(Text::from)
}

/// Keeps the data of a shop on its sign. [`State::seen`] is to be forgotten after it.
pub fn save(view: &View<'_>, pos: BlockPos, shop: &Shop) -> Result<()> {
    let data = shop
        .encode()
        .map_err(|e| soulshale_plugin::Error::msg(e.to_string()))?;
    view.ctx
        .world(view.world)
        .block_entity_at(pos)
        .put_data(SHOP_DATA, data)
}

/// Writes the text of a shop on its sign and waxes it, so nobody edits it.
pub fn write_sign(
    state: &State,
    view: &View<'_>,
    pos: BlockPos,
    shop: &Shop,
    item: Option<&Item>,
) -> Result<()> {
    let empty = item.is_some_and(|item| is_empty(view, pos, shop, item));
    let sign = view.ctx.world(view.world).block_entity_at(pos);
    let settings = state.settings();
    sign.set_sign_side(
        true,
        &SignSide {
            lines: lines(&settings, shop, item, empty),
            glowing: settings.colors.sign_glow,
            ..SignSide::default()
        },
    )?;
    sign.set_sign_waxed(true)
}

/// Whether a shop that sells has nothing left; an admin shop never runs out.
fn is_empty(view: &View<'_>, pos: BlockPos, shop: &Shop, item: &Item) -> bool {
    let (Some(offset), Some(_)) = (shop.container, shop.buy) else {
        return false;
    };
    if shop.owner == Owner::Admin {
        return false;
    }
    let at = crate::world::add(pos, offset);
    crate::inventory::Contents::block(view.ctx, view.world, at).is_ok_and(|c| c.count(item) == 0)
}

fn shop_place(world: WorldHandle, pos: BlockPos) -> Option<String> {
    Some(place(&world_key(world)?, pos.x, pos.y, pos.z))
}

/// Adds a shop to its owner's list.
pub fn register(state: &State, world: WorldHandle, pos: BlockPos, shop: &Shop) {
    if let (Some(owner), Some(place)) = (shop.owner_id(), shop_place(world, pos)) {
        state.store.update(|accounts| {
            accounts
                .entry(owner.to_owned())
                .or_default()
                .shops
                .insert(place);
        });
    }
}

/// A shop whose sign is gone: off the list, its item gone, the fee paid back once to an owner
/// who broke it.
pub fn gone(state: &State, view: &View<'_>, pos: BlockPos, shop: &Shop, by: Uuid, by_owner: bool) {
    state.seen.forget();
    display::remove(view, shop);
    let (Some(owner), Some(place)) = (shop.owner_id(), shop_place(view.world, pos)) else {
        record::removed(state, view.world, pos, shop, by);
        return;
    };
    let listed = state.store.update(|accounts| {
        accounts
            .get_mut(owner)
            .is_some_and(|account| account.remove_shop(&place))
    });
    if listed {
        record::removed(state, view.world, pos, shop, by);
    }
    let refund = state.settings().removal_refund().min(shop.fee);
    if let Some(account) = economy::uuid(owner).filter(|_| listed && by_owner && refund > 0) {
        pay_back(state, account, refund, shop.fee_account.clone());
    }
}

/// Closes a shop whose sign stays: the sign is blank again. No fee goes back.
pub fn end(state: &State, view: &View<'_>, pos: BlockPos, shop: &Shop, by: Uuid) -> Result<()> {
    let sign = view.ctx.world(view.world).block_entity_at(pos);
    sign.remove_data(SHOP_DATA)?;
    sign.set_sign_side(true, &SignSide::default())?;
    sign.set_sign_waxed(false)?;
    gone(state, view, pos, shop, by, false);
    Ok(())
}

/// Gives a fee back to its player from where it went, or keeps it for them while the economy
/// cannot: an account that no longer has the money pays once it has it again.
pub fn pay_back(state: &State, player: Uuid, cents: Cents, from: Option<String>) {
    let movement = Move {
        from,
        to: Some(economy::id(player)),
        cents,
    };
    let (tone, key) = if economy::apply(&movement).is_ok() {
        (Tone::Good, "shop.refunded")
    } else {
        trade::owe(state, economy::id(player), movement);
        (Tone::Bad, "shop.refund_later")
    };
    let settings = state.settings();
    let amount = texts::value(&settings, economy::format(cents));
    texts::tell(&settings, player, tone, key, [amount]);
}
