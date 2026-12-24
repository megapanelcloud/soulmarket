//! The settings of `config.toml`.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::logic::money::{self, Cents};

/// The `config.toml` a new server gets.
pub const DEFAULTS: &str = include_str!("../config.toml");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sneak {
    #[default]
    Stack,
    Everything,
    Off,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Shops {
    pub containers: Vec<String>,
    pub max_quantity: u32,
    pub max_per_player: u32,
    pub admin_name: String,
    pub creation_fee: f64,
    pub removal_refund: f64,
    pub allow_sell_above_buy: bool,
    pub display_item: bool,
    pub blocked_items: Vec<String>,
    pub limits: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Trade {
    pub sneak: Sneak,
    pub partial: bool,
    pub reverse_buttons: bool,
    pub ignore_creative: bool,
    pub cooldown: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Tax {
    pub percent: f64,
    pub admin_percent: f64,
    pub account: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Protection {
    pub hoppers_take: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Notifications {
    pub owner: bool,
    pub batch_seconds: u64,
    pub offline_summary: bool,
    pub stock_warning_seconds: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Feedback {
    pub sounds: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Logging {
    /// A line in the server log per trade and removed shop.
    pub trades: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Colors {
    pub accent: String,
    pub text: String,
    pub value: String,
    pub good: String,
    pub bad: String,
    pub sign_owner: String,
    pub sign_amount: String,
    pub sign_buy: String,
    pub sign_sell: String,
    pub sign_item: String,
    pub sign_glow: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    pub config_version: u32,
    pub language: String,
    pub shops: Shops,
    pub trade: Trade,
    pub tax: Tax,
    pub protection: Protection,
    pub notifications: Notifications,
    pub feedback: Feedback,
    pub logging: Logging,
    pub colors: Colors,
}

impl Default for Shops {
    fn default() -> Self {
        Self {
            containers: ["chest", "trapped_chest", "barrel", "shulker_box"]
                .map(str::to_owned)
                .to_vec(),
            max_quantity: 3456,
            max_per_player: 100,
            admin_name: "Admin Shop".to_owned(),
            creation_fee: 0.0,
            removal_refund: 0.0,
            allow_sell_above_buy: false,
            display_item: true,
            blocked_items: Vec::new(),
            limits: BTreeMap::new(),
        }
    }
}

impl Default for Trade {
    fn default() -> Self {
        Self {
            sneak: Sneak::Stack,
            partial: true,
            reverse_buttons: false,
            ignore_creative: true,
            cooldown: 250,
        }
    }
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            owner: true,
            batch_seconds: 3,
            offline_summary: true,
            stock_warning_seconds: 600,
        }
    }
}

impl Default for Feedback {
    fn default() -> Self {
        Self { sounds: true }
    }
}

impl Default for Logging {
    fn default() -> Self {
        Self { trades: true }
    }
}

impl Default for Colors {
    fn default() -> Self {
        let c = str::to_owned;
        Self {
            accent: c("#f5b942"),
            text: c("#c9c9c9"),
            value: c("#ffffff"),
            good: c("#7ed957"),
            bad: c("#ff6b6b"),
            sign_owner: c("black"),
            sign_amount: c("black"),
            sign_buy: c("#0b4f17"),
            sign_sell: c("#7d0000"),
            sign_item: c("#15156b"),
            sign_glow: true,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            config_version: 1,
            language: "en_us".to_owned(),
            shops: Shops::default(),
            trade: Trade::default(),
            tax: Tax::default(),
            protection: Protection::default(),
            notifications: Notifications::default(),
            feedback: Feedback::default(),
            logging: Logging::default(),
            colors: Colors::default(),
        }
    }
}

impl Settings {
    /// Reads the file's text; values out of range are set to the nearest sensible one.
    pub fn parse(text: &str) -> Result<Settings, String> {
        let mut settings: Settings = toml::from_str(text).map_err(|e| e.to_string())?;
        let shops = &mut settings.shops;
        shops.max_quantity = shops.max_quantity.clamp(1, 3456);
        if shops.admin_name.trim().is_empty() {
            "Admin Shop".clone_into(&mut shops.admin_name);
        }
        for name in &mut shops.blocked_items {
            *name = full_key(name);
        }
        settings.trade.cooldown = settings.trade.cooldown.clamp(0, 60_000);
        let notify = &mut settings.notifications;
        notify.batch_seconds = notify.batch_seconds.clamp(0, 600);
        Ok(settings)
    }

    pub fn creation_fee(&self) -> Cents {
        money::from_f64(self.shops.creation_fee).min(money::MAX_PRICE)
    }

    pub fn removal_refund(&self) -> Cents {
        money::from_f64(self.shops.removal_refund).min(money::MAX_PRICE)
    }

    /// Whether no shop may trade this item.
    pub fn blocked(&self, key: &str) -> bool {
        self.shops
            .blocked_items
            .iter()
            .any(|blocked| blocked == key)
    }

    /// Whether shops may sell from blocks of this key.
    pub fn is_container(&self, key: &str) -> bool {
        let path = key.strip_prefix("minecraft:").unwrap_or(key);
        self.shops.containers.iter().any(|c| {
            let c = c.strip_prefix("minecraft:").unwrap_or(c);
            c == path || (c == "shulker_box" && path.ends_with("_shulker_box"))
        })
    }
}

/// An item name of the config as a key.
fn full_key(name: &str) -> String {
    let name = name.trim().to_lowercase().replace(' ', "_");
    if name.contains(':') {
        name
    } else {
        format!("minecraft:{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_is_the_default() {
        let read = Settings::parse(DEFAULTS).unwrap();
        let default = Settings::default();
        assert_eq!(format!("{read:?}"), format!("{default:?}"));
    }

    #[test]
    fn values_are_checked() {
        let read = Settings::parse(
            "[shops]\nmax-quantity = 0\nadmin-name = \" \"\nblocked-items = [\"Bedrock\"]\ncreation-fee = -3.0",
        )
        .unwrap();
        assert_eq!(read.shops.max_quantity, 1);
        assert_eq!(read.shops.admin_name, "Admin Shop");
        assert!(read.blocked("minecraft:bedrock") && !read.blocked("minecraft:stone"));
        assert_eq!(read.creation_fee(), 0);
        assert!(Settings::parse("shops = 3").is_err());
    }

    #[test]
    fn every_shulker_box_is_one_entry() {
        let settings = Settings::default();
        assert!(settings.is_container("minecraft:red_shulker_box"));
        assert!(settings.is_container("minecraft:shulker_box"));
        assert!(settings.is_container("minecraft:barrel"));
        assert!(!settings.is_container("minecraft:ender_chest"));
    }
}
