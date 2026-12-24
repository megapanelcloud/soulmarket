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

    /// Keeps a trade for when the owner comes back.
    pub fn keep(&mut self, side: Side, item: &str, amount: u32, cents: Cents) {
        if !add(&mut self.away, side, item, amount, cents) {
            self.more_away = self.more_away.saturating_add(1);
        }
    }
}

/// Adds a trade to the summaries; `false` when a further line does not fit.
pub fn add(list: &mut Vec<Summary>, side: Side, item: &str, amount: u32, cents: Cents) -> bool {
    let sold = side == Side::Buy;
    if let Some(line) = list.iter_mut().find(|s| s.sold == sold && s.item == item) {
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
        item: item.to_owned(),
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

    #[test]
    fn trades_of_one_item_add_up() {
        let mut account = Account::default();
        account.keep(Side::Buy, "Stone", 64, 100);
        account.keep(Side::Buy, "Stone", 32, 50);
        account.keep(Side::Sell, "Stone", 1, 1);
        assert_eq!(account.away.len(), 2);
        assert_eq!(account.away[0].amount, 96);
        assert_eq!(account.away[0].cents, 150);
        assert_eq!(account.away[0].trades, 2);
    }

    #[test]
    fn the_list_of_the_away_has_an_end() {
        let mut account = Account::default();
        for n in 0..=MAX_AWAY {
            account.keep(Side::Buy, &n.to_string(), 1, 1);
        }
        assert_eq!(account.away.len(), MAX_AWAY);
        assert_eq!(account.more_away, 1);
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
}
