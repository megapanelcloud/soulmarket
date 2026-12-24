//! Paying what the journal says is due. Each move leaves the journal before its money moves, so
//! no restart pays it a second time; without that line no money moves.

use super::journal::{Line, Move, Open};

/// Why not everything was paid.
#[derive(Debug, PartialEq, Eq)]
pub enum Stopped<E> {
    /// The journal cannot be written.
    Journal,
    /// The money did not move. `reopened`: the journal holds it as due again.
    Refused { why: E, reopened: bool },
}

/// Pays the moves of `due` one by one and takes the paid ones out of it. What is left in it is
/// still to be paid.
pub fn pay<E>(
    due: &mut Open,
    mut note: impl FnMut(Line) -> bool,
    mut apply: impl FnMut(&Move) -> Result<(), E>,
) -> (Vec<Move>, Option<Stopped<E>>) {
    let mut paid = Vec::new();
    while let Some((first, rest)) = due.moves.split_first() {
        let first = first.clone();
        let without = if rest.is_empty() {
            Line::Done(due.number)
        } else {
            Line::Open(Open {
                moves: rest.to_vec(),
                ..due.clone()
            })
        };
        if !note(without) {
            return (paid, Some(Stopped::Journal));
        }
        if let Err(why) = apply(&first) {
            let reopened = note(Line::Open(due.clone()));
            return (paid, Some(Stopped::Refused { why, reopened }));
        }
        due.moves.remove(0);
        paid.push(first);
    }
    // Nothing was left to pay.
    if paid.is_empty() && !note(Line::Done(due.number)) {
        return (paid, Some(Stopped::Journal));
    }
    (paid, None)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::logic::journal::apply;

    fn due() -> Open {
        let movement = |to: &str, cents| Move {
            from: Some("o".to_owned()),
            to: Some(to.to_owned()),
            cents,
        };
        Open {
            number: 1,
            client: "c".to_owned(),
            moves: vec![movement("c", 100), movement("t", 5)],
            before: 0,
            paid: true,
            refund: true,
            undone: true,
        }
    }

    /// A journal that takes `writes` more lines, and an economy that refuses one amount.
    fn run(writes: usize, refuses: i64) -> (Open, Vec<Open>, Vec<i64>, Option<Stopped<()>>) {
        let journal = RefCell::new((writes, vec![due()]));
        let mut money = Vec::new();
        let mut entry = due();
        let (paid, stopped) = pay(
            &mut entry,
            |line| {
                let mut journal = journal.borrow_mut();
                if journal.0 == 0 {
                    return false;
                }
                journal.0 -= 1;
                apply(&mut journal.1, line);
                true
            },
            |movement| {
                // Whatever moves is no longer due in the journal.
                let open = &journal.borrow().1;
                assert!(open.iter().all(|t| !t.moves.contains(movement)));
                if movement.cents == refuses {
                    return Err(());
                }
                money.push(movement.cents);
                Ok(())
            },
        );
        assert_eq!(paid.len(), money.len());
        (entry, journal.into_inner().1, money, stopped)
    }

    #[test]
    fn everything_is_paid_once_and_closed() {
        let (entry, journal, money, stopped) = run(9, 0);
        assert!(entry.moves.is_empty() && journal.is_empty());
        assert_eq!((money, stopped), (vec![100, 5], None));
    }

    #[test]
    fn no_money_moves_without_the_journal() {
        let (entry, journal, money, stopped) = run(0, 0);
        assert_eq!(entry, due());
        assert_eq!(journal, [due()]);
        assert_eq!((money, stopped), (vec![], Some(Stopped::Journal)));
        let (entry, journal, money, stopped) = run(1, 0);
        assert_eq!((entry.moves.len(), money), (1, vec![100]));
        assert_eq!(journal, [entry]);
        assert_eq!(stopped, Some(Stopped::Journal));
    }

    #[test]
    fn refused_money_stays_due() {
        for (refuses, left, paid) in [(100, 2, vec![]), (5, 1, vec![100])] {
            let (entry, journal, money, stopped) = run(9, refuses);
            assert_eq!((entry.moves.len(), money), (left, paid));
            assert_eq!(journal, [entry]);
            let refused = Stopped::Refused {
                why: (),
                reopened: true,
            };
            assert_eq!(stopped, Some(refused));
        }
    }
}
