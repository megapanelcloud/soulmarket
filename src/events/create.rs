//! A new shop: who owns it, what it trades and whether all of that is allowed.

mod checks;
mod product;

pub use checks::shop_limit;

use std::sync::Arc;

use soulshale_plugin::{
    BlockPos, Ctx, Owner as TaskOwner, Player, Result, Uuid, WorldHandle, scheduler,
};

use crate::display;
use crate::economy::{self, Failure};
use crate::item::Item;
use crate::logic::chest::Offset;
use crate::logic::shop::{Owner, Shop};
use crate::logic::sign::Request;
use crate::shops;
use crate::state::State;
use crate::texts::{Tone, sentence, tell, value};
use crate::trade;
use crate::world::{Found, View, add};

/// Why there is no shop: the key of a message and what fills it.
pub struct Refusal(&'static str, Vec<String>);

impl Refusal {
    fn new(key: &'static str) -> Refusal {
        Refusal(key, Vec::new())
    }

    fn with(key: &'static str, arg: impl Into<String>) -> Refusal {
        Refusal(key, vec![arg.into()])
    }
}

type Check<T> = Result<std::result::Result<T, Refusal>>;

/// Returns early from a `Check` with the refusal or the value.
macro_rules! passed {
    ($check:expr) => {
        match $check? {
            Ok(value) => value,
            Err(refusal) => return Ok(Err(refusal)),
        }
    };
}

fn refuse(state: &State, player: Uuid, refusal: Refusal) {
    let settings = state.settings();
    let args = refusal.1.into_iter().map(|a| value(&settings, a));
    tell(
        &settings,
        player,
        Tone::Bad,
        refusal.0,
        args.collect::<Vec<_>>(),
    );
}

pub fn create(
    state: &Arc<State>,
    ctx: &Ctx<'_>,
    world: WorldHandle,
    pos: BlockPos,
    player: Uuid,
    request: &Request,
) -> Result<()> {
    let view = state.view(ctx, world);
    if view.block(pos).sign.is_none() || view.shop_at(pos).is_some() {
        return Ok(());
    }
    match plan(state, &view, pos, player, request) {
        Ok(Ok(Some((shop, item)))) => open(state, &view, pos, player, shop, item),
        Ok(Ok(None)) => Ok(()),
        Ok(Err(refusal)) => {
            refuse(state, player, refusal);
            Ok(())
        }
        Err(e) => {
            refuse(state, player, Refusal::new("create.failed"));
            Err(e)
        }
    }
}

type Planned = Option<(Shop, Option<Item>)>;

/// The shop the sign asks for; `None` when the sign is not meant as one.
fn plan(
    state: &Arc<State>,
    view: &View<'_>,
    pos: BlockPos,
    player: Uuid,
    request: &Request,
) -> Check<Planned> {
    let settings = state.settings();
    let Some(sign) = view.block(pos).sign else {
        return Ok(Ok(None));
    };
    let container: Option<Offset> =
        view.find_container(pos, sign, |key| settings.is_container(key));
    // Bare numbers without a chest are somebody's list.
    if !request.marked && container.is_none() {
        return Ok(Ok(None));
    }
    if !trade::ready(state) {
        return Ok(Err(Refusal::new("create.no_journal")));
    }
    let owner = passed!(checks::owner(&settings, player, &request.owner));
    passed!(checks::permissions_and_prices(&settings, player, request));
    if let Some(offset) = container {
        passed!(checks::access(state, view, pos, offset, player, &owner));
    } else if owner != Owner::Admin {
        return Ok(Err(Refusal::new("create.no_chest")));
    }
    passed!(checks::limit(state, view, player, &owner));
    let item = passed!(product::item(state, view, pos, container, &request.item));
    let shop = Shop {
        owner,
        quantity: request.quantity,
        buy: request.prices.buy,
        sell: request.prices.sell,
        item: item.as_ref().map(Item::snbt).transpose()?,
        container,
        fee: 0,
        fee_account: None,
        display: None,
    };
    if !shop.fits_sign() {
        return Ok(Err(Refusal::new("create.item_too_large")));
    }
    Ok(Ok(Some((shop, item))))
}

/// Takes the fee and writes the shop on its sign.
fn open(
    state: &State,
    view: &View<'_>,
    pos: BlockPos,
    player: Uuid,
    mut shop: Shop,
    item: Option<Item>,
) -> Result<()> {
    let settings = state.settings();
    match checks::take_fee(&settings, player, &shop.owner) {
        Ok((fee, account)) => (shop.fee, shop.fee_account) = (fee, account),
        Err((cost, why)) => {
            let refusal = if why == Failure::Full {
                Refusal::new(trade::tax_account_full(state))
            } else {
                Refusal::with("create.no_money", economy::format(cost))
            };
            refuse(state, player, refusal);
            return Ok(());
        }
    }
    show_item(state, view, pos, &mut shop, item.as_ref());
    let written = shops::save(view, pos, &shop)
        .and_then(|()| shops::write_sign(state, view, pos, &shop, item.as_ref()));
    if let Err(e) = written {
        if shop.fee > 0 {
            shops::pay_back(state, player, shop.fee, shop.fee_account.clone());
        }
        return Err(e);
    }
    state.seen.forget();
    shops::register(state, view.world, pos, &shop);
    announce(state, player, &shop, item.as_ref());
    Ok(())
}

fn show_item(state: &State, view: &View<'_>, pos: BlockPos, shop: &mut Shop, item: Option<&Item>) {
    let Some(item) = item.filter(|_| state.settings().shops.display_item) else {
        return;
    };
    match display::create(view, pos, shop, item) {
        Ok(entity) => shop.display = entity,
        Err(e) => soulshale_plugin::warn!("the item of a shop cannot be shown: {e}"),
    }
}

/// Says that the shop is open and how it is used.
fn announce(state: &State, player: Uuid, shop: &Shop, item: Option<&Item>) {
    let settings = state.settings();
    if shop.fee > 0 {
        let fee = value(&settings, economy::format(shop.fee));
        tell(&settings, player, Tone::Plain, "create.fee", [fee]);
    }
    let Some(item) = item else {
        tell(&settings, player, Tone::Accent, "create.pick_item", []);
        return;
    };
    let quantity = value(&settings, shop.quantity.to_string());
    tell(
        &settings,
        player,
        Tone::Good,
        "create.done",
        [quantity, item.component()],
    );
    let hint = match (shop.buy.is_some(), shop.sell.is_some()) {
        (true, true) => "create.hint_both",
        (true, false) => "create.hint_buy",
        _ => "create.hint_sell",
    };
    let right_left = if settings.trade.reverse_buttons {
        ["left", "right"]
    } else {
        ["right", "left"]
    };
    let buttons = right_left.map(|b| {
        let key = format!("button.{b}");
        sentence(&settings, Tone::Value, &key, [])
    });
    tell(&settings, player, Tone::Plain, hint, buttons);
}

/// Takes a shop's new container, with the same checks as for a new shop.
pub fn reconnect(
    state: &State,
    view: &View<'_>,
    player: Uuid,
    found: Found,
    item: Option<Item>,
) -> Result<()> {
    let Found { pos, mut shop, .. } = found;
    let Some(offset) = shop.container else {
        return Ok(());
    };
    let may = checks::access(state, view, pos, offset, player, &shop.owner)?;
    let fits = match may {
        Ok(()) => product::fits(view, add(pos, offset), item.as_ref())?,
        refused => refused,
    };
    if let Err(refusal) = fits {
        refuse(state, player, refusal);
        return Ok(());
    }
    display::remove(view, &shop);
    shop.display = None;
    show_item(state, view, pos, &mut shop, item.as_ref());
    shops::save(view, pos, &shop)?;
    state.seen.forget();
    shops::write_sign(state, view, pos, &shop, item.as_ref())?;
    let settings = state.settings();
    tell(&settings, player, Tone::Good, "shop.reconnected", []);
    Ok(())
}

/// The item an owner picked for a shop that had none.
pub fn set_item_later(
    state: &Arc<State>,
    world: WorldHandle,
    pos: BlockPos,
    player: Uuid,
    data: String,
) -> Result<()> {
    let state = Arc::clone(state);
    scheduler::run_on(TaskOwner::of_block(world, pos), 0, move |ctx| {
        let view = state.view(ctx, world);
        let Some(found) = view.shop_at(pos).filter(|f| f.shop.item.is_none()) else {
            return Ok(());
        };
        if !Player::new(player).name().is_ok_and(|n| !n.is_empty()) {
            return Ok(());
        }
        let item = Item::parse(&data)?;
        if state.settings().blocked(&item.key) {
            refuse(&state, player, Refusal::new("create.blocked_item"));
            return Ok(());
        }
        if let Some(container) = found.container()
            && let Err(refusal) = product::fits(&view, container, Some(&item))?
        {
            refuse(&state, player, refusal);
            return Ok(());
        }
        let mut shop = found.shop;
        shop.item = Some(item.snbt()?);
        if !shop.fits_sign() {
            refuse(&state, player, Refusal::new("create.item_too_large"));
            return Ok(());
        }
        show_item(&state, &view, pos, &mut shop, Some(&item));
        shops::save(&view, pos, &shop)?;
        shops::write_sign(&state, &view, pos, &shop, Some(&item))?;
        announce(&state, player, &Shop { fee: 0, ..shop }, Some(&item));
        Ok(())
    })?;
    Ok(())
}
