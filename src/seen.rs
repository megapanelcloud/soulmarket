//! What hoppers found out about a place: whether it is a shop's container. A server with many
//! hoppers asks thousands of times a second, and looking costs a call for every block around.

use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};
use std::time::{Duration, Instant};

use soulshale_plugin::{BlockPos, WorldHandle};

/// An answer is looked up again after this, for shops that commands or other plugins made.
const KEEP: Duration = Duration::from_secs(10);
/// From this many places on everything is forgotten.
const MOST: usize = 20_000;

type Place = (u32, u32, i32, i32, i32);

#[derive(Debug, Default)]
pub struct Seen(RwLock<HashMap<Place, (bool, Instant)>>);

fn place(world: WorldHandle, pos: BlockPos) -> Place {
    (world.index, world.generation, pos.x, pos.y, pos.z)
}

impl Seen {
    pub fn get(&self, world: WorldHandle, pos: BlockPos) -> Option<bool> {
        let places = self.0.read().unwrap_or_else(PoisonError::into_inner);
        places
            .get(&place(world, pos))
            .filter(|(_, at)| at.elapsed() < KEEP)
            .map(|&(shop, _)| shop)
    }

    pub fn note(&self, world: WorldHandle, pos: BlockPos, shop: bool) {
        let mut places = self.0.write().unwrap_or_else(PoisonError::into_inner);
        if places.len() >= MOST {
            places.clear();
        }
        places.insert(place(world, pos), (shop, Instant::now()));
    }

    /// Something about shops or containers changed.
    pub fn forget(&self) {
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_kept_per_place_until_something_changes() {
        let seen = Seen::default();
        let world = WorldHandle {
            index: 1,
            generation: 1,
        };
        let pos = BlockPos { x: 1, y: 2, z: 3 };
        assert_eq!(seen.get(world, pos), None);
        seen.note(world, pos, true);
        assert_eq!(seen.get(world, pos), Some(true));
        assert_eq!(seen.get(world, BlockPos { x: 2, y: 2, z: 3 }), None);
        let other = WorldHandle {
            generation: 2,
            ..world
        };
        assert_eq!(seen.get(other, pos), None);
        seen.forget();
        assert_eq!(seen.get(world, pos), None);
    }
}
