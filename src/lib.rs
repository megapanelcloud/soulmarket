//! SoulMarket: player shops made of a chest and a sign.
//!
//! A native Soulshale port of the Bukkit plugin `ChestShop` by Acrobot and contributors
//! (LGPL-2.1), under the GPL-3.0; see `NOTICE`.

use std::sync::Arc;

use soulshale_plugin::{Concurrent, ConcurrentPlugin, Ctx, Load, Result, data_dir};

use crate::config::Settings;
use crate::state::State;
use crate::storage::Store;

pub mod access;
pub mod commands;
pub mod config;
pub mod display;
pub mod economy;
pub mod events;
pub mod inventory;
pub mod item;
pub mod logic;
pub mod menus;
pub mod notices;
pub mod permissions;
pub mod placeholders;
pub mod record;
pub mod seen;
pub mod shops;
pub mod state;
pub mod storage;
pub mod texts;
pub mod trade;
pub mod world;

/// The plugin.
#[derive(Debug)]
pub struct SoulMarket(Arc<State>);

/// The settings of `config.toml`, or why they cannot be read.
pub fn read_settings() -> std::result::Result<Settings, String> {
    let file = data_dir().map_err(|e| e.to_string())?.join("config.toml");
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    Settings::parse(&text)
}

/// The settings to start with: a broken file means the defaults, so shops stay protected.
fn start_settings() -> Settings {
    read_settings().unwrap_or_else(|why| {
        soulshale_plugin::error!(
            "config.toml: {why}; the default settings are used until /market reload"
        );
        Settings::default()
    })
}

impl ConcurrentPlugin for SoulMarket {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        if let Err(e) = load.config(config::DEFAULTS) {
            soulshale_plugin::error!("config.toml cannot be written: {e}");
        }
        let settings = start_settings();
        texts::use_language(&settings);
        permissions::register(load, settings.shops.limits.keys())?;
        // Loads also with files it cannot write: shops stay protected, only trading stops.
        let (store, open) = Store::open(&data_dir()?);
        let lock_events = [
            load.event_kind("lockblock:check")?,
            load.event_kind("lockblock:owner")?,
        ];
        let state = Arc::new(State::new(settings, Arc::new(store), open, lock_events));

        events::register(load)?;
        commands::register(load)?;
        placeholders::register(&state)?;
        Ok(SoulMarket(state))
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        self.0.load_item_keys()?;
        trade::warn_unknown_tax_account(&self.0.settings());
        trade::recover(&self.0);
        Ok(())
    }

    fn disable(&self, ctx: &Ctx<'_>) -> Result<()> {
        menus::info::close_all(&self.0, ctx);
        // Puts what the journal could not take before into the file, such as a fee still due. It
        // fails at once when the file still cannot be written, which the store has said.
        let _ = self.0.store.writable();
        self.0.store.save();
        Ok(())
    }
}

soulshale_plugin::export_plugin!(concurrent SoulMarket);
