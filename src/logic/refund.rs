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

/// Pays the moves of `due` one by one and takes the paid ones out of it. A refused one stays in
/// it and the others are still paid. What is left in it is still to be paid.
pub fn pay<E>(
    due: &mut Open,
    mut note: impl FnMut(Line) -> bool,
    mut apply: impl FnMut(&Move) -> Result<(), E>,
) -> (Vec<Move>, Option<Stopped<E>>) {
    let mut paid = Vec::new();
    let mut refused = None;
    let mut at = 0;
    while let Some(movement) = due.moves.get(at).cloned() {
        let mut rest = due.clone();
        rest.moves.remove(at);
        let without = if rest.moves.is_empty() {
            Line::Done(due.number)
        } else {
            Line::Open(rest)
        };
        if !note(without) {
            return (paid, Some(Stopped::Journal));
        }
        if let Err(why) = apply(&movement) {
            if !note(Line::Open(due.clone())) {
                // The journal lacks it: the caller notes it again before anything else.
                let reopened = false;
                return (paid, Some(Stopped::Refused { why, reopened }));
            }
            refused.get_or_insert(why);
            at += 1;
            continue;
        }
        due.moves.remove(at);
        paid.push(movement);
    }
    if let Some(why) = refused {
        let reopened = true;
        return (paid, Some(Stopped::Refused { why, reopened }));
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
        // The other amount is paid either way.
        for (refuses, left, paid) in [(100, 1, vec![5]), (5, 1, vec![100])] {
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
