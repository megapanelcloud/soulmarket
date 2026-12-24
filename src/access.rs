//! Asking the protection plugins who may use a block: the shared protection service and
//! `LockBlock`'s event `lockblock:check`.

use soulshale_plugin::services::{self, Action};
use soulshale_plugin::{BlockPos, Result, Uuid, World};

use crate::economy;
use crate::logic::lock;
use crate::logic::shop::Shop;
use crate::state::{State, dimension};
use crate::world::{Found, View, same};

/// Asks `LockBlock` whether a player (`-`: anybody) may use a block; yes without it.
fn lock_lets(state: &State, view: &View<'_>, player: &str, pos: BlockPos) -> Result<bool> {
    let Some(world) = dimension(view.world) else {
        return Ok(true);
    };
    let question = lock::question(player, pos.x, pos.y, pos.z, &world);
    Ok(!view.ctx.fire(state.lock_check, question.as_bytes())?)
}

fn service_lets(view: &View<'_>, player: Uuid, pos: BlockPos) -> Result<bool> {
    services::may(Some(player), Action::Interact, World(view.world), pos)
}

/// Whether a player who is here may use a block.
pub fn may_open(state: &State, view: &View<'_>, player: Uuid, pos: BlockPos) -> Result<bool> {
    Ok(service_lets(view, player, pos)? && lock_lets(state, view, &economy::id(player), pos)?)
}

/// Whether a container is locked against somebody.
pub fn locked(state: &State, view: &View<'_>, container: BlockPos) -> Result<bool> {
    for half in view.halves(container) {
        if !lock_lets(state, view, "-", half)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the player (32 hex digits) owns the lock of a container. `LockBlock` cancels its
/// question for the owner, so that no answer is a no.
pub fn owns_lock(
    state: &State,
    view: &View<'_>,
    player: &str,
    container: BlockPos,
) -> Result<bool> {
    let Some(world) = dimension(view.world) else {
        return Ok(false);
    };
    for half in view.halves(container) {
        let question = lock::question(player, half.x, half.y, half.z, &world);
        if view.ctx.fire(state.owner_event, question.as_bytes())? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Why a shop may not sell from its container.
#[derive(Clone, Copy, Debug)]
pub enum Refused {
    /// Another owner's shop is on it too.
    Taken,
    /// Its owner may not use it.
    Locked,
}

/// Whether a player's shop may still use its container, asked for an owner who is away too.
pub fn shop_may_use(
    state: &State,
    view: &View<'_>,
    found: &Found,
    container: BlockPos,
) -> Result<std::result::Result<(), Refused>> {
    let Some(owner) = found.shop.owner_id() else {
        return Ok(Ok(()));
    };
    let taken = view
        .shops_touching(container)
        .iter()
        .any(|other| !same(other.pos, found.pos) && foreign(&other.shop, owner));
    if taken {
        return Ok(Err(Refused::Taken));
    }
    let Some(uuid) = economy::uuid(owner) else {
        return Ok(Err(Refused::Locked));
    };
    for half in view.halves(container) {
        if !service_lets(view, uuid, half)? || !lock_lets(state, view, owner, half)? {
            return Ok(Err(Refused::Locked));
        }
    }
    Ok(Ok(()))
}

/// Whether a shop sells from the container for somebody else than `owner`.
fn foreign(shop: &Shop, owner: &str) -> bool {
    shop.owner_id().is_some_and(|other| other != owner)
}
