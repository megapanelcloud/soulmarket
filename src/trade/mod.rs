//! One click at a shop: checks, money, items and what everybody is told. It runs as a task of
//! the clicking player, where every change of the world applies at once.

mod commit;
mod feedback;
mod moves;

use std::sync::Arc;

use soulshale_plugin::{BlockPos, Ctx, Player, Result, Uuid, WorldHandle, abi};

use crate::access;
use crate::config::{Settings, Sneak};
use crate::economy;
use crate::inventory::Contents;
use crate::item::Item;
use crate::logic::block;
use crate::logic::shop::{Owner, Shop};
use crate::logic::slots::{self, Slot};
use crate::logic::trade::{Limit, Offer, Side, plan};
use crate::permissions as node;
use crate::shops;
use crate::state::State;
use crate::texts::{Tone, tell};
use crate::world::{Found, View, add};

pub use commit::{MARK, give_back, owe, recover};
pub use moves::{tax_account, unknown_tax_account, warn_unknown_tax_account};

/// How far a player may be from the sign, also for the menu.
const REACH: f64 = 8.0;

/// What a player asked for.
#[derive(Clone, Copy, Debug)]
pub struct Click {
    pub side: Side,
    pub sneak: bool,
}

/// A trade that passed every check.
struct Trade<'a> {
    client: Uuid,
    found: &'a Found,
    item: Item,
    side: Side,
    amount: u32,
    /// What the buyer pays.
    total: i64,
    chest: Option<Contents>,
    bag: Contents,
}

/// Why nothing is traded, as the key of a message.
struct Stop(&'static str);

pub fn run(
    state: &Arc<State>,
    ctx: &Ctx<'_>,
    world: WorldHandle,
    pos: BlockPos,
    client: Uuid,
    click: Click,
) -> Result<()> {
    let view = state.view(ctx, world);
    let Some(found) = view.shop_at(pos) else {
        return Ok(());
    };
    let settings = state.settings();
    match check(state, &view, &settings, &found, client, click) {
        Ok(Ok(trade)) => moves::carry_out(state, &view, &settings, trade),
        Ok(Err(stop)) => {
            feedback::refused(state, &view, &settings, &found, client, stop.0);
            Ok(())
        }
        Err(e) => {
            tell(&settings, client, Tone::Bad, "trade.failed", []);
            Err(e)
        }
    }
}

fn allowed(view: &View<'_>, found: &Found, client: Uuid) -> Result<bool> {
    let at = view.ctx.entity(client).location()?;
    let pos = found.pos;
    let distance = [
        at.pos.x - (f64::from(pos.x) + 0.5),
        at.pos.y - f64::from(pos.y),
        at.pos.z - (f64::from(pos.z) + 0.5),
    ]
    .map(|d| d * d)
    .into_iter()
    .sum::<f64>();
    Ok(at.world.index == view.world.index
        && at.world.generation == view.world.generation
        && distance <= REACH * REACH)
}

/// Why this player may not trade this side here at all.
fn barred(settings: &Settings, shop: &Shop, client: Uuid, side: Side) -> Result<Option<Stop>> {
    if shop.owner_id() == Some(economy::id(client).as_str()) {
        return Ok(Some(Stop("trade.own")));
    }
    let permission = match side {
        Side::Buy => node::BUY,
        Side::Sell => node::SELL,
    };
    if !node::has(client, permission) {
        return Ok(Some(Stop("error.permission")));
    }
    if settings.trade.ignore_creative
        && Player::new(client).info()?.game_mode == abi::game_mode::CREATIVE
    {
        return Ok(Some(Stop("trade.creative")));
    }
    Ok(None)
}

fn check<'a>(
    state: &State,
    view: &View<'_>,
    settings: &Settings,
    found: &'a Found,
    client: Uuid,
    click: Click,
) -> Result<std::result::Result<Trade<'a>, Stop>> {
    let shop = &found.shop;
    if !allowed(view, found, client)? {
        return Ok(Err(Stop("trade.far")));
    }
    if let Some(stop) = barred(settings, shop, client, click.side)? {
        return Ok(Err(stop));
    }
    let Some(data) = &shop.item else {
        return Ok(Err(Stop("trade.pending")));
    };
    let item = Item::parse(data)?;
    // Also shops made before the item was blocked.
    if settings.blocked(&item.key) {
        return Ok(Err(Stop("trade.blocked")));
    }
    let (price, none) = match click.side {
        Side::Buy => (shop.buy, "trade.no_buying"),
        Side::Sell => (shop.sell, "trade.no_selling"),
    };
    let Some(price) = price else {
        return Ok(Err(Stop(none)));
    };
    if price > 0 && !economy::available() {
        return Ok(Err(Stop("error.no_economy")));
    }
    let chest = match shop.container {
        Some(offset) if shop.owner != Owner::Admin => {
            let at = add(found.pos, offset);
            let key = &view.block(at).key;
            if !settings.is_container(key) {
                return Ok(Err(Stop("trade.no_chest")));
            }
            if click.side == Side::Sell && block::nests(key, &item.key) {
                return Ok(Err(Stop("trade.no_nesting")));
            }
            if let Err(stop) = may_sell_from(state, view, found, at)? {
                return Ok(Err(stop));
            }
            Some(Contents::block(view.ctx, view.world, at)?)
        }
        _ if shop.owner != Owner::Admin => return Ok(Err(Stop("trade.no_chest"))),
        _ => None,
    };
    let bag = Contents::player(view.ctx, client)?;
    let in_chest = chest.as_ref().map(|c| (c.count(&item), c.room(&item)));
    let (stock, room) = match click.side {
        Side::Buy => (in_chest.map_or(u32::MAX, |c| c.0), bag.room(&item)),
        Side::Sell => (bag.count(&item), in_chest.map_or(u32::MAX, |c| c.1)),
    };
    let payer = match click.side {
        Side::Buy => Some(client),
        Side::Sell => shop.owner_id().and_then(economy::uuid),
    };
    let wanted = wanted(settings, shop, &item, click, stock);
    let offer = Offer {
        side: click.side,
        price,
        unit: shop.quantity,
        wanted,
        stock,
        room,
        money: payer.map(economy::balance),
        partial: settings.trade.partial,
        step: economy::step(),
    };
    Ok(match plan(&offer) {
        Ok(deal) => Ok(Trade {
            client,
            found,
            item,
            side: click.side,
            amount: deal.amount,
            total: deal.total,
            chest,
            bag,
        }),
        Err(limit) => Err(Stop(short_of(limit, click.side))),
    })
}

/// Asks again at every trade: a container may have been locked or replaced since the shop
/// was made.
fn may_sell_from(
    state: &State,
    view: &View<'_>,
    found: &Found,
    at: BlockPos,
) -> Result<std::result::Result<(), Stop>> {
    Ok(match access::shop_may_use(state, view, found, at)? {
        Ok(locked) => {
            if locked != found.shop.locked {
                let shop = Shop {
                    locked,
                    ..found.shop.clone()
                };
                shops::save(view, found.pos, &shop)?;
            }
            Ok(())
        }
        Err(access::Refused::Taken) => Err(Stop("trade.taken")),
        Err(access::Refused::Locked) => Err(Stop("trade.locked")),
    })
}

/// How many the click asks for.
fn wanted(settings: &Settings, shop: &Shop, item: &Item, click: Click, stock: u32) -> u32 {
    if !click.sneak {
        return shop.quantity;
    }
    match settings.trade.sneak {
        Sneak::Stack => item.max_stack.max(1),
        // Everything from an endless shop is a stack.
        Sneak::Everything if stock == u32::MAX => item.max_stack.max(1),
        Sneak::Everything => stock.clamp(1, settings.shops.max_quantity),
        Sneak::Off => shop.quantity,
    }
}

fn short_of(limit: Limit, side: Side) -> &'static str {
    match (limit, side) {
        (Limit::Stock, Side::Buy) => "trade.no_stock",
        (Limit::Stock, Side::Sell) => "trade.no_items",
        (Limit::Room, Side::Buy) => "trade.inventory_full",
        (Limit::Room, Side::Sell) => "trade.shop_full",
        (Limit::Money, Side::Buy) => "trade.no_money",
        (Limit::Money, Side::Sell) => "trade.owner_no_money",
        (Limit::TooLittle, _) => "trade.too_little",
    }
}

/// The slot changes of a trade on both sides.
type Changes = (Option<Vec<(usize, u32)>>, Vec<(usize, u32)>);

fn changes(trade: &Trade<'_>) -> Option<Changes> {
    let view = |contents: &Contents| -> Vec<Slot> { contents.view(&trade.item) };
    let (amount, max) = (trade.amount, trade.item.max_stack);
    let bag = view(&trade.bag);
    let chest = trade.chest.as_ref().map(view);
    Some(match trade.side {
        Side::Buy => {
            let chest = match &chest {
                Some(slots) => Some(slots::take(slots, amount)?),
                None => None,
            };
            (chest, slots::put(&bag, amount, max)?)
        }
        Side::Sell => {
            let chest = match &chest {
                Some(slots) => Some(slots::put(slots, amount, max)?),
                None => None,
            };
            (chest, slots::take(&bag, amount)?)
        }
    })
}
