//! Clicks on shop signs and containers.

use std::sync::Arc;

use soulshale_plugin::abi::events::interact;
use soulshale_plugin::abi::{game_mode, hand};
use soulshale_plugin::event::InteractEvent;
use soulshale_plugin::{Ctx, Event as _, Owner, Player, Result, Uuid, scheduler};

use crate::access;
use crate::economy;
use crate::logic::shop;
use crate::logic::trade::Side;
use crate::menus;
use crate::permissions as node;
use crate::state::State;
use crate::texts::{Tone, tell};
use crate::trade::{self, Click};
use crate::world::{Found, View, holds};

/// Whether this player owns the shop.
pub fn owns(found: &Found, player: Uuid) -> bool {
    found.shop.owner_id() == Some(economy::id(player).as_str())
}

/// Whether a player may look into a shop's container and change its item.
pub fn manages(found: &Found, player: Uuid) -> bool {
    match &found.shop.owner {
        shop::Owner::Admin => node::has(player, node::ADMINSHOP),
        shop::Owner::Player { .. } => owns(found, player) || node::has(player, node::OTHERS),
    }
}

/// Whether the player owns the lock of the shop's container. It stays theirs, whoever's shop
/// is on it.
pub fn lock_owner(state: &State, view: &View<'_>, found: &Found, player: Uuid) -> Result<bool> {
    match found.container() {
        Some(at) => access::owns_lock(state, view, &economy::id(player), at),
        None => Ok(false),
    }
}

pub fn on_interact(state: &Arc<State>, ctx: &Ctx<'_>, e: &mut InteractEvent<'_>) -> Result<()> {
    let action = e.action();
    if action != interact::USE_ON_BLOCK && action != interact::LEFT_CLICK_BLOCK {
        return Ok(());
    }
    let view = state.view(ctx, e.world());
    let pos = e.pos();
    if view.block(pos).sign.is_some() {
        match view.shop_at(pos) {
            Some(found) => on_sign(state, &view, e, &found, action == interact::USE_ON_BLOCK),
            None => Ok(()),
        }
    } else if action == interact::USE_ON_BLOCK {
        on_container(state, &view, e)
    } else {
        Ok(())
    }
}

/// Whether breaking the sign is meant: the owner's left click, or somebody else who may, who
/// sneaks or is in creative mode.
fn breaks(state: &State, view: &View<'_>, found: &Found, player: Uuid) -> Result<bool> {
    if owns(found, player) {
        return Ok(true);
    }
    let creative = Player::new(player).info()?.game_mode == game_mode::CREATIVE;
    if !creative && !view.ctx.entity(player).sneaking()? {
        return Ok(false);
    }
    Ok(manages(found, player) || lock_owner(state, view, found, player)?)
}

fn on_sign(
    state: &Arc<State>,
    view: &View<'_>,
    e: &mut InteractEvent<'_>,
    found: &Found,
    right: bool,
) -> Result<()> {
    let player = e.player();
    if !right && breaks(state, view, found, player)? {
        return Ok(());
    }
    e.cancel();
    if right && e.hand() != hand::MAIN {
        return Ok(());
    }
    if found.shop.item.is_none() {
        return set_item(state, e, found);
    }
    let settings = state.settings();
    if right && owns(found, player) {
        return menus::info::open_later(state, e.world(), found.pos, player);
    }
    if !state.may_click(player) {
        return Ok(());
    }
    let side = if right != settings.trade.reverse_buttons {
        Side::Buy
    } else {
        Side::Sell
    };
    let click = Click {
        side,
        sneak: view.ctx.entity(player).sneaking()?,
    };
    let state = Arc::clone(state);
    let (world, pos) = (e.world(), found.pos);
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        trade::run(&state, ctx, world, pos, player, click)
    })?;
    Ok(())
}

/// A shop without an item takes the one its owner clicks it with.
fn set_item(state: &Arc<State>, e: &mut InteractEvent<'_>, found: &Found) -> Result<()> {
    let player = e.player();
    let settings = state.settings();
    if !manages(found, player) {
        tell(&settings, player, Tone::Bad, "trade.pending", []);
        return Ok(());
    }
    if e.item().is_empty() {
        tell(&settings, player, Tone::Accent, "create.pick_item", []);
        return Ok(());
    }
    let item = e.item().to_owned()?.to_snbt()?;
    super::create::set_item_later(state, e.world(), found.pos, player, item)
}

/// Somebody else's shop container shows the shop instead of opening.
fn on_container(state: &Arc<State>, view: &View<'_>, e: &mut InteractEvent<'_>) -> Result<()> {
    let pos = e.pos();
    if !state.settings().is_container(&view.block(pos).key) {
        return Ok(());
    }
    let halves = view.halves(pos);
    let shops: Vec<Found> = view
        .shops_touching(pos)
        .into_iter()
        .filter(|f| {
            f.shop
                .container
                .is_some_and(|o| holds(&halves, crate::world::add(f.pos, o)))
        })
        .collect();
    let player = e.player();
    let Some(first) = shops.first() else {
        return Ok(());
    };
    if shops.iter().any(|f| manages(f, player))
        || access::owns_lock(state, view, &economy::id(player), pos)?
    {
        return Ok(());
    }
    // Sneaking with something in the hand places it instead of opening.
    if view.ctx.entity(player).sneaking()? && !e.item().is_empty() {
        return Ok(());
    }
    e.cancel();
    if e.hand() == hand::MAIN {
        menus::info::open_later(state, e.world(), first.pos, player)?;
    }
    Ok(())
}
