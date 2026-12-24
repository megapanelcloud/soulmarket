//! What is kept per player: shops, earnings and what happened while they were away.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::money::Cents;
use super::trade::Side;

/// The most different lines kept for a player who is away.
pub const MAX_AWAY: usize = 40;

/// Trades of one kind with one item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// Customers bought from the owner; else they sold to the owner.
    pub sold: bool,
    pub item: String,
    /// The translation key of an item without a name of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub amount: u64,
    /// What the owner got (sold) or paid.
    pub cents: Cents,
    pub trades: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Where the player's shop signs are, as [`place`] writes it.
    #[serde(default)]
    pub shops: BTreeSet<String>,
    /// No messages about customers.
    #[serde(default)]
    pub quiet: bool,
    #[serde(default)]
    pub earned: Cents,
    #[serde(default)]
    pub spent: Cents,
    #[serde(default)]
    pub trades: u64,
    #[serde(default)]
    pub away: Vec<Summary>,
    /// Trades that did not fit into `away` any more.
    #[serde(default)]
    pub more_away: u32,
    /// What happened to shops while the player was away.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub events: BTreeSet<ShopEvent>,
}

/// The most shop events kept for a player who is away.
pub const MAX_EVENTS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Happened {
    /// The shop could not trade: its chest counted as locked against the owner.
    Locked,
    /// The owner of the chest's lock broke the chest or the sign.
    TakenBack,
}

/// Something that happened to a shop at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ShopEvent {
    pub what: Happened,
    pub at: (i32, i32, i32),
}

impl Account {
    /// Counts a trade of a customer at a shop of this player; `side` is the customer's.
    pub fn count(&mut self, side: Side, cents: Cents) {
        self.trades = self.trades.saturating_add(1);
        match side {
            Side::Buy => self.earned = self.earned.saturating_add(cents),
            Side::Sell => self.spent = self.spent.saturating_add(cents),
        }
    }

    /// Takes a shop off the list; `false` when it was not on it. Every block that takes part
    /// in a break looks whether the sign is gone, and only the first may pay a fee back.
    pub fn remove_shop(&mut self, place: &str) -> bool {
        self.shops.remove(place)
    }

    /// Keeps a shop event for when the owner comes back, once each.
    pub fn keep_event(&mut self, event: ShopEvent) {
        if self.events.len() < MAX_EVENTS {
            self.events.insert(event);
        }
    }

    /// Keeps a trade for when the owner comes back.
    pub fn keep(&mut self, side: Side, item: Named<'_>, amount: u32, cents: Cents) {
        if !add(&mut self.away, side, item, amount, cents) {
            self.more_away = self.more_away.saturating_add(1);
        }
    }
}

/// An item as a message names it: in words, and its translation key if it has no own name.
#[derive(Clone, Copy, Debug)]
pub struct Named<'a> {
    pub name: &'a str,
    pub key: Option<&'a str>,
}

/// Adds a trade to the summaries; `false` when a further line does not fit.
pub fn add(
    list: &mut Vec<Summary>,
    side: Side,
    item: Named<'_>,
    amount: u32,
    cents: Cents,
) -> bool {
    let sold = side == Side::Buy;
    let same =
        |s: &&mut Summary| s.sold == sold && s.item == item.name && s.key.as_deref() == item.key;
    if let Some(line) = list.iter_mut().find(same) {
        line.amount = line.amount.saturating_add(u64::from(amount));
        line.cents = line.cents.saturating_add(cents);
        line.trades = line.trades.saturating_add(1);
        return true;
    }
    if list.len() >= MAX_AWAY {
        return false;
    }
    list.push(Summary {
        sold,
        item: item.name.to_owned(),
        key: item.key.map(str::to_owned),
        amount: u64::from(amount),
        cents,
        trades: 1,
    });
    true
}

/// A shop sign's place as text.
pub fn place(dimension: &str, x: i32, y: i32, z: i32) -> String {
    format!("{dimension} {x} {y} {z}")
}

/// The place a text names.
pub fn parse_place(text: &str) -> Option<(&str, i32, i32, i32)> {
    let mut words = text.split(' ');
    let dimension = words.next()?;
    let mut number = || words.next()?.parse().ok();
    Some((dimension, number()?, number()?, number()?))
}

/// The most shops a player may have: the highest limit among the groups they are in, else
/// `default`; `0` means no limit.
pub fn limit(default: u32, groups: impl IntoIterator<Item = u32>) -> Option<u32> {
    let mut best = default;
    for limit in groups {
        if limit == 0 || (best != 0 && limit > best) {
            best = limit;
        }
    }
    (best != 0).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Named<'_> {
        Named { name, key: None }
    }

    #[test]
    fn trades_of_one_item_add_up() {
        let mut account = Account::default();
        account.keep(Side::Buy, named("Stone"), 64, 100);
        account.keep(Side::Buy, named("Stone"), 32, 50);
        account.keep(Side::Sell, named("Stone"), 1, 1);
        assert_eq!(account.away.len(), 2);
        assert_eq!(account.away[0].amount, 96);
        assert_eq!(account.away[0].cents, 150);
        assert_eq!(account.away[0].trades, 2);
    }

    #[test]
    fn the_list_of_the_away_has_an_end() {
        let mut account = Account::default();
        for n in 0..=MAX_AWAY {
            account.keep(Side::Buy, named(&n.to_string()), 1, 1);
        }
        assert_eq!(account.away.len(), MAX_AWAY);
        assert_eq!(account.more_away, 1);
    }

    #[test]
    fn a_renamed_item_is_not_the_plain_one() {
        let mut account = Account::default();
        let plain = Named {
            name: "Stone",
            key: Some("block.minecraft.stone"),
        };
        account.keep(Side::Buy, plain, 1, 1);
        account.keep(Side::Buy, named("Stone"), 1, 1);
        assert_eq!(account.away.len(), 2);
        // Accounts written before the key was kept still read.
        let old = r#"{"away":[{"sold":true,"item":"Stone","amount":1,"cents":1,"trades":1}]}"#;
        let old: Account = serde_json::from_str(old).unwrap();
        assert_eq!(old.away[0].key, None);
    }

    #[test]
    fn a_shop_goes_only_once() {
        let mut account = Account::default();
        account.shops.insert("a 1 2 3".to_owned());
        assert!(account.remove_shop("a 1 2 3"));
        assert!(!account.remove_shop("a 1 2 3"));
    }

    #[test]
    fn places_round_trip() {
        let text = place("minecraft:the_nether", 1, -64, 3);
        assert_eq!(
            parse_place(&text),
            Some(("minecraft:the_nether", 1, -64, 3))
        );
        assert_eq!(parse_place("x 1 2"), None);
    }

    #[test]
    fn the_highest_limit_counts() {
        assert_eq!(limit(10, []), Some(10));
        assert_eq!(limit(10, [5, 30]), Some(30));
        assert_eq!(limit(10, [0]), None);
        assert_eq!(limit(0, [5]), None);
    }

    #[test]
    fn shop_events_are_kept_once_and_not_endlessly() {
        let mut account = Account::default();
        let locked = |x| ShopEvent {
            what: Happened::Locked,
            at: (x, 0, 0),
        };
        account.keep_event(locked(0));
        account.keep_event(locked(0));
        assert_eq!(account.events.len(), 1);
        (1..100).for_each(|x| account.keep_event(locked(x)));
        assert_eq!(account.events.len(), MAX_EVENTS);
    }
}
