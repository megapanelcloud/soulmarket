//! The view of one shop: what it trades, for how much and how many are left, with buttons to
//! trade. Owners see it too, without the buttons.

use std::sync::Arc;

use soulshale_plugin::abi::events::{click, menu_flag};
use soulshale_plugin::event::{ClickEvent, DragEvent, Event as _, MenuEvent};
use soulshale_plugin::{
    BlockPos, Component, Ctx, LockedSlots, Menu, Owner, Result, Text, Uuid, WorldHandle, scheduler,
};

use super::items;
use crate::logic::trade::Side;
use crate::state::{State, lock};
use crate::texts::{Tone, local, parse_color, tell};
use crate::trade::{self, Click};
use crate::world::{Found, same};

const ROWS: u32 = 3;
const SIZE: u32 = ROWS * 9;

/// The slots of the menu.
pub const BUY: u32 = 11;
pub const ITEM: u32 = 13;
pub const SELL: u32 = 15;
pub const CLOSE: u32 = 22;

/// An open shop menu.
#[derive(Clone, Copy, Debug)]
pub struct Session {
    /// The menu's id; 0 while it opens.
    pub container: u32,
    pub world: WorldHandle,
    pub pos: BlockPos,
}

/// Opens the menu in a task of the player: the server refuses menus from a player's command or
/// click.
pub fn open_later(
    state: &Arc<State>,
    world: WorldHandle,
    pos: BlockPos,
    player: Uuid,
) -> Result<()> {
    let state = Arc::clone(state);
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        open(&state, ctx, world, pos, player)
    })?;
    Ok(())
}

fn open(
    state: &Arc<State>,
    ctx: &Ctx<'_>,
    world: WorldHandle,
    pos: BlockPos,
    player: Uuid,
) -> Result<()> {
    let view = state.view(ctx, world);
    let Some(found) = view.shop_at(pos) else {
        return Ok(());
    };
    let settings = state.settings_for(player);
    let title = Component::text(local(&settings, "menu.title", &[]));
    let title = Text::from(title.color(parse_color("dark_gray")));
    let mut menu = Menu::chest(ROWS, title);
    for (slot, stack) in items::all(state, &view, &found, player)? {
        menu = menu.set(slot, stack);
    }
    let session = Session {
        container: 0,
        world,
        pos,
    };
    lock(&state.menus).insert(player.to_u128(), session);
    match ctx.player(player).open(&menu) {
        Ok(container) => {
            let session = Session {
                container,
                ..session
            };
            lock(&state.menus).insert(player.to_u128(), session);
            Ok(())
        }
        Err(e) => {
            lock(&state.menus).remove(&player.to_u128());
            tell(&settings, player, Tone::Bad, "menu.failed", []);
            Err(e)
        }
    }
}

/// Shows the current numbers in an open menu.
pub fn refresh(state: &State, ctx: &Ctx<'_>, found: &Found, player: Uuid) -> Result<()> {
    let Some(session) = lock(&state.menus).get(&player.to_u128()).copied() else {
        return Ok(());
    };
    if !same(session.pos, found.pos) {
        return Ok(());
    }
    let view = state.view(ctx, session.world);
    for (slot, stack) in items::all(state, &view, found, player)? {
        ctx.player(player).menu().set_slot(slot, &stack)?;
    }
    Ok(())
}

fn ours(state: &State, player: Uuid, flags: u32) -> Option<Session> {
    if flags & menu_flag::PLUGIN == 0 {
        return None;
    }
    lock(&state.menus).get(&player.to_u128()).copied()
}

pub fn on_click(state: &Arc<State>, _ctx: &Ctx<'_>, e: &mut ClickEvent<'_>) -> Result<()> {
    let player = e.player();
    let Some(session) = ours(state, player, e.flags()) else {
        return Ok(());
    };
    let refused = e.is_cancelled();
    LockedSlots::top(SIZE).guard_click(e);
    let Ok(slot) = u32::try_from(e.slot()) else {
        return Ok(());
    };
    let sneak = match e.click() {
        click::PICKUP => false,
        click::QUICK_MOVE => true,
        _ => return Ok(()),
    };
    if refused {
        return Ok(());
    }
    let side = match slot {
        BUY => Side::Buy,
        SELL => Side::Sell,
        CLOSE => return close_later(player),
        _ => return Ok(()),
    };
    if !state.may_click(player) {
        return Ok(());
    }
    let state = Arc::clone(state);
    let Session { world, pos, .. } = session;
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        trade::run(&state, ctx, world, pos, player, Click { side, sneak })
    })?;
    Ok(())
}

fn close_later(player: Uuid) -> Result<()> {
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        ctx.player(player).menu().close()
    })?;
    Ok(())
}

pub fn on_drag(state: &State, e: &mut DragEvent<'_>) {
    if ours(state, e.player(), e.flags()).is_some() {
        LockedSlots::top(SIZE).guard_drag(e);
    }
}

/// Closes every open shop menu. Once the plugin is gone nothing guards them, and their symbols
/// would be items anybody could take.
pub fn close_all(state: &State, ctx: &Ctx<'_>) {
    let open = std::mem::take(&mut *lock(&state.menus));
    for player in open.into_keys() {
        if let Err(e) = ctx.player(Uuid::from_u128(player)).close_menu() {
            soulshale_plugin::warn!("a shop menu could not be closed: {e}");
        }
    }
}

pub fn on_close(state: &State, e: &MenuEvent<'_>) {
    let mut menus = lock(&state.menus);
    let key = e.player().to_u128();
    if menus
        .get(&key)
        .is_some_and(|s| s.container == e.container())
    {
        menus.remove(&key);
    }
}
