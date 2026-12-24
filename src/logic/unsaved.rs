//! Trades that are done for the players but not yet known to be on the disk.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default)]
pub struct Unsaved {
    /// The trade numbers of each player, by UUID.
    players: BTreeMap<u128, BTreeSet<i64>>,
    /// A check is on its way.
    checking: bool,
}

impl Unsaved {
    /// Takes a trade; `true` when a check has to be started for it.
    pub fn add(&mut self, player: u128, number: i64) -> bool {
        self.players.entry(player).or_default().insert(number);
        !std::mem::replace(&mut self.checking, true)
    }

    pub fn players(&self) -> Vec<u128> {
        self.players.keys().copied().collect()
    }

    /// Takes out the trades of a player that data with this number on it holds.
    pub fn saved(&mut self, player: u128, mark: i64) -> Vec<i64> {
        let Some(open) = self.players.get_mut(&player) else {
            return Vec::new();
        };
        let later = open.split_off(&mark.saturating_add(1));
        let done = std::mem::replace(open, later);
        if open.is_empty() {
            self.players.remove(&player);
        }
        done.into_iter().collect()
    }

    /// After a check: `true` when another one is needed, else none is on its way any more.
    pub fn again(&mut self) -> bool {
        self.checking = !self.players.is_empty();
        self.checking
    }

    /// The check could not be started; the next trade tries again.
    pub fn not_started(&mut self) {
        self.checking = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_check_runs_while_trades_wait() {
        let mut unsaved = Unsaved::default();
        assert!(unsaved.add(1, 10));
        assert!(!unsaved.add(1, 11));
        assert!(!unsaved.add(2, 12));
        assert_eq!(unsaved.players(), [1, 2]);
        assert!(unsaved.again());
        unsaved.saved(1, 11);
        unsaved.saved(2, 12);
        assert!(!unsaved.again());
        assert!(unsaved.add(2, 13));
        unsaved.not_started();
        assert!(unsaved.add(2, 14));
    }

    #[test]
    fn a_saved_number_covers_the_trades_before_it() {
        let mut unsaved = Unsaved::default();
        for number in [5, 7, 9] {
            unsaved.add(1, number);
        }
        assert_eq!(unsaved.saved(1, 4), Vec::<i64>::new());
        assert_eq!(unsaved.saved(1, 7), [5, 7]);
        assert_eq!(unsaved.saved(2, 100), Vec::<i64>::new());
        assert_eq!(unsaved.saved(1, 9), [9]);
        assert!(unsaved.players().is_empty());
    }
}
