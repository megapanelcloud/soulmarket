//! Trades that are done for the players but not yet known to be on the disk. A player whose
//! data is not there yet is looked at less and less often.

use std::collections::{BTreeMap, BTreeSet};

/// The longest pause between two looks at a player, in rounds of the check: one minute.
const MAX_PAUSE: u32 = 120;

#[derive(Debug, Default)]
struct Waiting {
    numbers: BTreeSet<i64>,
    /// Rounds from the next look to the one after it.
    pause: u32,
    /// Rounds still to skip.
    skip: u32,
}

#[derive(Debug, Default)]
pub struct Unsaved {
    /// What waits for each player, by UUID.
    players: BTreeMap<u128, Waiting>,
    /// A check is on its way.
    checking: bool,
}

impl Unsaved {
    /// Takes a trade; `true` when a check has to be started for it.
    pub fn add(&mut self, player: u128, number: i64) -> bool {
        let waiting = self.players.entry(player).or_default();
        waiting.numbers.insert(number);
        // Something new: look soon again.
        (waiting.pause, waiting.skip) = (1, 0);
        !std::mem::replace(&mut self.checking, true)
    }

    /// The players to look at in this round.
    pub fn due(&mut self) -> Vec<u128> {
        let mut due = Vec::new();
        for (&player, waiting) in &mut self.players {
            if waiting.skip > 0 {
                waiting.skip -= 1;
                continue;
            }
            waiting.skip = waiting.pause - 1;
            waiting.pause = waiting.pause.saturating_mul(2).min(MAX_PAUSE);
            due.push(player);
        }
        due
    }

    /// Takes out the trades of a player that data with this number on it holds.
    pub fn saved(&mut self, player: u128, mark: i64) -> Vec<i64> {
        let Some(open) = self.players.get_mut(&player) else {
            return Vec::new();
        };
        let later = open.numbers.split_off(&mark.saturating_add(1));
        let done = std::mem::replace(&mut open.numbers, later);
        if open.numbers.is_empty() {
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
        assert_eq!(unsaved.due(), [1, 2]);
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
        assert!(unsaved.due().is_empty());
    }

    /// The rounds in which player 1 is looked at.
    fn looks(unsaved: &mut Unsaved, rounds: u32) -> Vec<u32> {
        (0..rounds).filter(|_| unsaved.due() == [1]).collect()
    }

    #[test]
    fn the_pause_grows_to_a_minute_and_a_new_trade_resets_it() {
        let mut unsaved = Unsaved::default();
        unsaved.add(1, 1);
        let rounds = looks(&mut unsaved, 500);
        assert_eq!(rounds, [0, 1, 3, 7, 15, 31, 63, 127, 247, 367, 487]);
        unsaved.add(1, 2);
        assert_eq!(looks(&mut unsaved, 8), [0, 1, 3, 7]);
    }
}
