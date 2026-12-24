//! Asking the protection plugins who may use a block: the shared protection service and
//! `LockBlock`'s event `lockblock:check`.

use soulshale_plugin::services::{self, Action};
use soulshale_plugin::{BlockPos, DataHolder, Player, Result, Uuid, World};

use crate::economy;
use crate::logic::lock::{self, Answers};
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

/// Who locked a container, kept on it.
const CLAIMER: &str = "soulmarket:claimer";

/// Keeps who is about to lock a block, when it is a container.
pub fn note_claim(state: &State, view: &View<'_>, pos: BlockPos, player: Uuid) -> Result<()> {
    if state.settings().is_container(&view.block(pos).key) {
        let container = view.ctx.world(view.world).block_entity_at(pos);
        container.put_data(CLAIMER, economy::id(player))?;
    }
    Ok(())
}

/// Whether the owner is who locked the container, when somebody was seen doing so.
fn claimed_by(view: &View<'_>, container: BlockPos, owner: &str) -> Result<Option<bool>> {
    let mut answer = None;
    for half in view.halves(container) {
        let entity = view.ctx.world(view.world).block_entity_at(half);
        if let Some(claimer) = entity.get_data::<String>(CLAIMER)? {
            answer = Some(answer.unwrap_or(true) && claimer == owner);
        }
    }
    Ok(answer)
}

/// Why a shop may not sell from its container.
#[derive(Clone, Copy, Debug)]
pub enum Refused {
    /// Another owner's shop is on it too.
    Taken,
    /// Its owner may not use it.
    Locked,
}

/// Whether a player's shop may still use its container. `Ok` carries what to remember about
/// its lock for when the owner is away.
pub fn shop_may_use(
    state: &State,
    view: &View<'_>,
    found: &Found,
    container: BlockPos,
) -> Result<std::result::Result<bool, Refused>> {
    let Some(owner) = found.shop.owner_id() else {
        return Ok(Ok(false));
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
    let online = Player::new(uuid).name().is_ok();
    let mut answers = Answers {
        owner_online: online,
        service: true,
        lock: true,
        locked: locked(state, view, container)?,
        locked_before: found.shop.locked,
        claimed_by_owner: claimed_by(view, container, owner)?,
    };
    for half in view.halves(container) {
        answers.service &= service_lets(view, uuid, half)?;
        if online {
            answers.lock &= lock_lets(state, view, owner, half)?;
        }
    }
    Ok(match (answers.allowed(), online) {
        (false, _) => Err(Refused::Locked),
        (true, true) => Ok(answers.locked),
        (true, false) => Ok(found.shop.locked),
    })
}

/// Whether a shop sells from the container for somebody else than `owner`.
fn foreign(shop: &Shop, owner: &str) -> bool {
    shop.owner_id().is_some_and(|other| other != owner)
}
