//! What the handlers share. No lock here is held while the server is called.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant};

use soulshale_plugin::{Ctx, Result, Uuid, World, WorldHandle, registry_entries};

use crate::config::Settings;
use crate::logic::journal::Open;
use crate::logic::unsaved::Unsaved;
use crate::menus::info::Session;
use crate::notices::Batch;
use crate::seen::Seen;
use crate::storage::Store;
use crate::world::{Blocks, View};

#[derive(Debug)]
pub struct State {
    /// The event `LockBlock` answers: may this player open this block?
    pub lock_check: u32,
    /// The event `LockBlock` answers: does this player own the lock of this block?
    pub owner_event: u32,
    settings: RwLock<Arc<Settings>>,
    pub store: Arc<Store>,
    pub blocks: Blocks,
    /// Every item type, for names on signs.
    pub item_keys: RwLock<Arc<Vec<String>>>,
    /// The language each player's client told.
    locales: Mutex<HashMap<u128, String>>,
    /// The last trade of each player.
    clicks: Mutex<HashMap<u128, Instant>>,
    /// Whether the log was told that the tax account is full.
    pub told_tax_full: AtomicBool,
    /// The open shop menus.
    pub menus: Mutex<HashMap<u128, Session>>,
    /// Containers whose shop signs are about to be written again.
    pub refreshing: Mutex<HashSet<(String, i32, i32, i32)>>,
    /// Trades owners are about to hear of.
    pub batches: Mutex<HashMap<u128, Vec<Batch>>>,
    /// When an owner last heard that a shop is empty or full.
    pub warned: Mutex<HashMap<String, Instant>>,
    /// Trades the last run left open, until the server has read its players.
    pub open: Mutex<Vec<Open>>,
    /// Money still to be given back.
    pub owed: Mutex<Vec<Open>>,
    /// Owed notes whose money could not be given back was said once.
    pub told_owed: Mutex<HashSet<i64>>,
    /// Trades not yet known to be on the disk.
    pub unsaved: Mutex<Unsaved>,
    /// Which containers hoppers found to be a shop's.
    pub seen: Seen,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    pub fn new(settings: Settings, store: Arc<Store>, open: Vec<Open>, events: [u32; 2]) -> State {
        State {
            lock_check: events[0],
            owner_event: events[1],
            settings: RwLock::new(Arc::new(settings)),
            store,
            blocks: Blocks::default(),
            item_keys: RwLock::default(),
            locales: Mutex::default(),
            clicks: Mutex::default(),
            menus: Mutex::default(),
            refreshing: Mutex::default(),
            batches: Mutex::default(),
            warned: Mutex::default(),
            open: Mutex::new(open),
            owed: Mutex::default(),
            told_owed: Mutex::default(),
            told_tax_full: AtomicBool::new(false),
            unsaved: Mutex::default(),
            seen: Seen::default(),
        }
    }

    pub fn settings(&self) -> Arc<Settings> {
        Arc::clone(&self.settings.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn set_locale(&self, player: Uuid, locale: &str) {
        // Client input; a language code is short.
        if locale.len() <= 16 {
            lock(&self.locales).insert(player.to_u128(), locale.to_lowercase());
        }
    }

    /// The settings with the language of this player's client, for menus: the server translates
    /// chat for each player, but not the names and lore of items.
    pub fn settings_for(&self, player: Uuid) -> Arc<Settings> {
        let settings = self.settings();
        match lock(&self.locales).get(&player.to_u128()) {
            Some(locale) if *locale != settings.language => Arc::new(Settings {
                language: locale.clone(),
                ..(*settings).clone()
            }),
            _ => settings,
        }
    }

    pub fn replace_settings(&self, settings: Settings) {
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(settings);
        // Which blocks count as containers may be another list now.
        self.seen.forget();
    }

    /// The server knows its items once it has its data, so not before `enable`.
    pub fn load_item_keys(&self) -> Result<()> {
        let keys = registry_entries("minecraft:item")?;
        *self
            .item_keys
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(keys);
        Ok(())
    }

    pub fn item_keys(&self) -> Arc<Vec<String>> {
        Arc::clone(
            &self
                .item_keys
                .read()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    pub fn view<'a>(&'a self, ctx: &'a Ctx<'a>, world: WorldHandle) -> View<'a> {
        View {
            ctx,
            world,
            blocks: &self.blocks,
            max_quantity: self.settings().shops.max_quantity,
        }
    }

    /// Whether a player may trade again; notes the time when so.
    pub fn may_click(&self, player: Uuid) -> bool {
        let wait = Duration::from_millis(self.settings().trade.cooldown);
        let now = Instant::now();
        let mut clicks = lock(&self.clicks);
        let soon = clicks
            .get(&player.to_u128())
            .is_some_and(|&at| now.duration_since(at) < wait);
        if !soon {
            clicks.insert(player.to_u128(), now);
        }
        !soon
    }

    pub fn forget(&self, player: Uuid) {
        lock(&self.clicks).remove(&player.to_u128());
        lock(&self.menus).remove(&player.to_u128());
        lock(&self.locales).remove(&player.to_u128());
    }
}

/// The key of a world that stays over restarts.
pub fn world_key(world: WorldHandle) -> Option<String> {
    let mut key = None;
    World(world)
        .info(|info| key = Some(format!("{:032x}", info.uid.to_u128())))
        .ok()?;
    key
}

/// The loaded world of a key.
pub fn find_world(key: &str) -> Option<WorldHandle> {
    World::all()
        .ok()?
        .into_iter()
        .map(|w| w.0)
        .find(|&w| world_key(w).as_deref() == Some(key))
}

/// The loaded world of a dimension key. `World::find` does not know all of them on every
/// server release.
pub fn find_dimension(name: &str) -> Option<WorldHandle> {
    World::all()
        .ok()?
        .into_iter()
        .map(|w| w.0)
        .find(|&w| dimension(w).as_deref() == Some(name))
}

/// The dimension key of a world, the name other plugins find it by.
pub fn dimension(world: WorldHandle) -> Option<String> {
    let mut name = None;
    World(world)
        .info(|info| {
            // SAFETY: the string is the server's and lives for this call, which copies it.
            #[expect(unsafe_code, reason = "the SDK has no safe reader of this string")]
            let text = unsafe { info.dimension.to_str() };
            name = text.map(str::to_owned);
        })
        .ok()?;
    name
}
