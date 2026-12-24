//! The placeholders `%soulmarket_...%`, answered from data the plugin already holds.

use std::sync::Arc;

use soulshale_plugin::services::{self, ServicePriority};
use soulshale_plugin::{Result, Uuid};

use crate::economy;
use crate::events::shop_limit;
use crate::logic::money::{self, Cents};
use crate::logic::stats::Account;
use crate::state::State;

pub fn register(state: &Arc<State>) -> Result<()> {
    let state = Arc::clone(state);
    services::register_placeholders(
        "soulmarket",
        ServicePriority::Normal,
        move |player, name| value(&state, player, name),
    )
}

/// A value; `None` for a placeholder that does not exist. Without a player the text of a
/// player's value is empty.
fn value(state: &State, player: Option<Uuid>, name: &str) -> Option<String> {
    if name == "version" {
        return Some(env!("CARGO_PKG_VERSION").to_owned());
    }
    let account = player.map(|p| {
        let id = economy::id(p);
        state
            .store
            .read(|accounts| accounts.get(&id).cloned().unwrap_or_default())
    });
    if name == "shop_limit" {
        let settings = state.settings();
        return Some(player.map_or_else(String::new, |p| {
            shop_limit(&settings, p).map_or_else(|| "∞".to_owned(), |n| n.to_string())
        }));
    }
    of_account(account.as_ref(), name)
}

fn of_account(account: Option<&Account>, name: &str) -> Option<String> {
    let text = |f: fn(&Account) -> String| Some(account.map_or_else(String::new, f));
    let amount = |cents: Cents| money::text(cents);
    match name {
        "shops" => text(|a| a.shops.len().to_string()),
        "trades" => text(|a| a.trades.to_string()),
        "earned" => account.map_or(Some(String::new()), |a| Some(amount(a.earned))),
        "spent" => account.map_or(Some(String::new()), |a| Some(amount(a.spent))),
        "notifications" => text(|a| if a.quiet { "off" } else { "on" }.to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_an_account() {
        let mut account = Account::default();
        account.shops.insert("a 1 2 3".to_owned());
        account.earned = 1050;
        account.quiet = true;
        let of = |name| of_account(Some(&account), name);
        assert_eq!(of("shops").as_deref(), Some("1"));
        assert_eq!(of("earned"), Some(money::text(1050)));
        assert_eq!(of("notifications").as_deref(), Some("off"));
        assert_eq!(of("nothing"), None);
        assert_eq!(of_account(None, "shops").as_deref(), Some(""));
        assert_eq!(of_account(None, "nothing"), None);
    }
}
