//! Closing a trade in the journal once the player data with its number is on disk. A save the
//! server only queued is lost with a server killed right then.

use std::sync::Arc;

use soulshale_plugin::nbt::{Compound, Nbt};
use soulshale_plugin::{OfflinePlayer, Owner, Result, Uuid, scheduler};

use super::MARK;
use crate::logic::journal::Line;
use crate::state::{State, lock};

/// Ticks between two looks at the disk.
const CHECK: u64 = 10;

/// Keeps the trade open until the player's data holds it.
pub fn await_disk(state: &Arc<State>, player: Uuid, number: i64) {
    let start = lock(&state.unsaved).add(player.to_u128(), number);
    if start {
        schedule(state);
    }
}

fn schedule(state: &Arc<State>) {
    let shared = Arc::clone(state);
    // Off the game's threads: it reads the player's file.
    let task = scheduler::run_on(Owner::Background, CHECK, move |_| {
        look(&shared);
        Ok(())
    });
    if task.is_err() {
        lock(&state.unsaved).not_started();
    }
}

fn look(state: &Arc<State>) {
    let players = lock(&state.unsaved).due();
    for player in players {
        match on_disk(Uuid::from_u128(player)) {
            Ok(Some(mark)) => {
                let done = lock(&state.unsaved).saved(player, mark);
                done.into_iter()
                    .for_each(|number| state.store.record(Line::Done(number)));
            }
            Ok(None) => {}
            Err(e) => soulshale_plugin::debug!("saved player data cannot be checked: {e}"),
        }
    }
    let again = lock(&state.unsaved).again();
    if again {
        schedule(state);
    }
}

/// The trade number in the player's saved data, once that data survives a killed server.
fn on_disk(player: Uuid) -> Result<Option<i64>> {
    let Some(mark) = saved_mark(player)? else {
        return Ok(None);
    };
    // Asked after the read: what was read, or something newer, is on disk then.
    Ok(OfflinePlayer::of(player).data_on_disk()?.then_some(mark))
}

/// The number of the last trade in a player's saved data.
pub(super) fn saved_mark(player: Uuid) -> Result<Option<i64>> {
    let Some(data) = OfflinePlayer::of(player).saved_data()? else {
        return Ok(None);
    };
    let root = Compound::from_bytes(&data)?;
    Ok(match root.get("BukkitValues") {
        Some(Nbt::Compound(values)) => values.get(MARK).and_then(Nbt::as_i64),
        _ => None,
    })
}
