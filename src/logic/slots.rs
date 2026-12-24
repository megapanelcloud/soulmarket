//! Counting and moving one kind of item in a row of slots.

/// A slot as far as one kind of item is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Empty,
    /// A stack of the traded item with this many.
    Match(u32),
    /// Something else.
    Other,
}

/// How many of the item the slots hold.
pub fn count(slots: &[Slot]) -> u32 {
    slots.iter().fold(0, |sum, slot| match slot {
        Slot::Match(n) => sum.saturating_add(*n),
        _ => sum,
    })
}

/// How many more of the item fit, with stacks of up to `max`.
pub fn room(slots: &[Slot], max: u32) -> u32 {
    slots.iter().fold(0, |sum, slot| {
        sum.saturating_add(match slot {
            Slot::Empty => max,
            Slot::Match(n) => max.saturating_sub(*n),
            Slot::Other => 0,
        })
    })
}

/// The new count of every slot that changes when `n` are taken; `None` when there are fewer.
pub fn take(slots: &[Slot], n: u32) -> Option<Vec<(usize, u32)>> {
    let mut left = n;
    let mut changes = Vec::new();
    for (at, slot) in slots.iter().enumerate().rev() {
        let Slot::Match(has) = *slot else { continue };
        let taken = has.min(left);
        if taken > 0 {
            changes.push((at, has - taken));
            left -= taken;
        }
    }
    (left == 0).then_some(changes)
}

/// The new count of every slot that changes when `n` are put in: stacks that are started
/// first, then empty slots. `None` when they do not all fit.
pub fn put(slots: &[Slot], n: u32, max: u32) -> Option<Vec<(usize, u32)>> {
    let mut left = n;
    let mut changes = Vec::new();
    let started = slots.iter().enumerate().filter_map(|(at, s)| match s {
        Slot::Match(has) => Some((at, *has)),
        _ => None,
    });
    let empty = slots
        .iter()
        .enumerate()
        .filter(|(_, s)| **s == Slot::Empty)
        .map(|(at, _)| (at, 0));
    for (at, has) in started.chain(empty) {
        let added = max.saturating_sub(has).min(left);
        if added > 0 {
            changes.push((at, has + added));
            left -= added;
        }
    }
    (left == 0).then_some(changes)
}

#[cfg(test)]
mod tests {
    use super::Slot::{Empty, Match, Other};
    use super::*;

    #[test]
    fn counts_and_room() {
        let slots = [Match(10), Other, Empty, Match(64)];
        assert_eq!(count(&slots), 74);
        assert_eq!(room(&slots, 64), 54 + 64);
        assert_eq!(room(&slots, 1), 1);
    }

    #[test]
    fn taking_all_or_nothing() {
        let slots = [Match(10), Other, Match(5)];
        assert_eq!(take(&slots, 7), Some(vec![(2, 0), (0, 8)]));
        assert_eq!(take(&slots, 15), Some(vec![(2, 0), (0, 0)]));
        assert_eq!(take(&slots, 16), None);
        assert_eq!(take(&slots, 0), Some(vec![]));
    }

    #[test]
    fn putting_fills_started_stacks_first() {
        let slots = [Empty, Match(60), Other, Empty];
        assert_eq!(put(&slots, 70, 64), Some(vec![(1, 64), (0, 64), (3, 2)]));
        assert_eq!(put(&slots, 133, 64), None);
        assert_eq!(put(&[Other], 1, 64), None);
    }
}
