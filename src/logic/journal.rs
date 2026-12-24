//! The record that makes a trade survive a killed server.
//!
//! The server saves a player's inventory and the chest together, the economy plugin saves money
//! at once. So a trade is noted before its money and items move, and the number of the trade is
//! put on the trading player, to be saved with the inventory. After a crash, a noted trade whose
//! number the saved player does not carry did not happen to the items, and its money goes back.
//! A server killed between the note and the confirmation that the money moved is told apart by
//! what the payer had before.

use serde::{Deserialize, Serialize};

use super::money::Cents;

/// Money that moved: `from` nobody is a deposit, `to` nobody a withdrawal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    pub cents: Cents,
}

impl Move {
    /// The move that takes this one back.
    pub fn reversed(&self) -> Move {
        Move {
            from: self.to.clone(),
            to: self.from.clone(),
            cents: self.cents,
        }
    }
}

/// A trade whose items are not known to be saved, or money still due to a player.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub number: i64,
    /// The player whose saved data tells whether the items moved.
    pub client: String,
    pub moves: Vec<Move>,
    /// What the payer had before the money moved.
    #[serde(default)]
    pub before: Cents,
    /// The money is known to have moved.
    #[serde(default)]
    pub paid: bool,
    /// Money still due: the moves are made as they are, nothing is left to find out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refund: bool,
    /// What is due comes from a trade that did not happen, not from a fee.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undone: bool,
}

impl Open {
    /// What is due when the items of this trade did not move.
    pub fn due(&self, moves: Vec<Move>) -> Open {
        Open {
            number: self.number,
            client: self.client.clone(),
            moves,
            before: 0,
            paid: true,
            refund: true,
            undone: !self.refund || self.undone,
        }
    }

    /// Who pays in this trade; `None` when the money comes from nobody.
    pub fn payer(&self) -> Option<&str> {
        self.moves.iter().find_map(|m| m.from.as_deref())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Line {
    Open(Open),
    Paid(i64),
    Done(i64),
}

pub fn line(entry: &Line) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string(entry)?;
    text.push('\n');
    Ok(text)
}

/// Takes one line into the list of open trades.
pub fn apply(open: &mut Vec<Open>, entry: Line) {
    match entry {
        // A second line of a trade takes the place of the first.
        Line::Open(trade) => {
            open.retain(|t| t.number != trade.number);
            open.push(trade);
        }
        Line::Paid(number) => {
            for trade in open.iter_mut().filter(|t| t.number == number) {
                trade.paid = true;
            }
        }
        Line::Done(number) => open.retain(|t| t.number != number),
    }
}

/// The trades of a journal file that are still open, oldest first. A line cut in half by a
/// crash is left out: what it would have told had not happened yet.
pub fn open_trades(text: &str) -> Vec<Open> {
    let mut open = Vec::new();
    for entry in text
        .lines()
        .filter_map(|l| serde_json::from_str::<Line>(l).ok())
    {
        apply(&mut open, entry);
    }
    open
}

/// The lines that hold exactly these trades.
pub fn rewrite(open: &[Open]) -> Result<String, serde_json::Error> {
    open.iter().map(|t| line(&Line::Open(t.clone()))).collect()
}

/// Whether the items of a trade are saved: the client carries its number or a later one.
pub fn committed(trade: &Open, mark: Option<i64>) -> bool {
    mark.is_some_and(|mark| mark >= trade.number)
}

/// The moves that undo a trade, last first; `balance` is what the payer has now. Money given out
/// of nothing is left alone: the economy plugin holds it back until the items are saved and drops
/// it itself, and taking it again here would take it twice.
pub fn undo(trade: &Open, balance: Cents) -> Vec<Move> {
    let mut gone = trade.before.saturating_sub(balance);
    let paid = trade.moves.iter().filter(|m| m.from.is_some());
    let mut happened: Vec<&Move> = paid
        .take_while(|m| {
            // Without the confirmation only what the payer's account lacks happened.
            let moved = trade.paid || gone >= m.cents;
            gone = gone.saturating_sub(m.cents);
            moved
        })
        .collect();
    happened.reverse();
    happened.into_iter().map(Move::reversed).collect()
}

/// The number of the next trade: it grows also over restarts and lost files.
pub fn next_number(last: i64, now_millis: i64) -> i64 {
    now_millis.max(last.saturating_add(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trade(number: i64) -> Open {
        Open {
            number,
            client: "c".to_owned(),
            moves: vec![
                Move {
                    from: Some("c".to_owned()),
                    to: Some("o".to_owned()),
                    cents: 100,
                },
                Move {
                    from: Some("o".to_owned()),
                    to: None,
                    cents: 5,
                },
            ],
            before: 1000,
            paid: true,
            refund: false,
            undone: false,
        }
    }

    #[test]
    fn done_trades_leave_the_journal() {
        let mut text = line(&Line::Open(trade(1))).unwrap();
        text += &line(&Line::Open(trade(2))).unwrap();
        text += &line(&Line::Done(1)).unwrap();
        text += "{\"Open\":{\"numb";
        assert_eq!(open_trades(&text), vec![trade(2)]);
        let mut unpaid = trade(3);
        unpaid.paid = false;
        let mut text = line(&Line::Open(unpaid.clone())).unwrap();
        assert_eq!(open_trades(&text), vec![unpaid]);
        text += &line(&Line::Paid(3)).unwrap();
        assert_eq!(open_trades(&text), vec![trade(3)]);
    }

    #[test]
    fn what_is_due_takes_the_place_of_its_trade() {
        let back = vec![trade(1).moves[0].reversed()];
        let due = trade(1).due(back.clone());
        assert!(due.refund && due.undone);
        assert_eq!(due.moves, back);
        let mut text = line(&Line::Open(trade(1))).unwrap();
        text += &line(&Line::Open(due.clone())).unwrap();
        assert_eq!(open_trades(&text), vec![due.clone()]);
        // A fee that is due stays a fee.
        let fee = Open {
            refund: true,
            ..trade(2)
        };
        assert!(!fee.due(Vec::new()).undone);
    }

    #[test]
    fn a_due_refund_stays_one_over_a_restart() {
        let due = Open {
            refund: true,
            ..trade(4)
        };
        let text = line(&Line::Open(due.clone())).unwrap();
        assert_eq!(open_trades(&text), vec![due]);
    }

    #[test]
    fn the_mark_on_the_player_decides() {
        assert!(committed(&trade(5), Some(5)));
        assert!(committed(&trade(5), Some(9)));
        assert!(!committed(&trade(5), Some(4)));
        assert!(!committed(&trade(5), None));
    }

    #[test]
    fn undoing_runs_backwards() {
        let undone = undo(&trade(1), 0);
        assert_eq!(undone[0].from, None);
        assert_eq!(undone[0].to.as_deref(), Some("o"));
        assert_eq!(undone[1].from.as_deref(), Some("o"));
        assert_eq!(undone[1].to.as_deref(), Some("c"));
    }

    #[test]
    fn money_from_nobody_is_not_taken_back() {
        let mut sale = trade(1);
        sale.moves = vec![Move {
            from: None,
            to: Some("c".to_owned()),
            cents: 100,
        }];
        assert_eq!(undo(&sale, 0), Vec::new());
    }

    #[test]
    fn without_a_confirmation_the_balance_decides() {
        let mut unpaid = trade(1);
        unpaid.paid = false;
        unpaid.moves[1].from = Some("c".to_owned());
        assert_eq!(undo(&unpaid, 1000), Vec::new());
        assert_eq!(undo(&unpaid, 900), vec![unpaid.moves[0].reversed()]);
        assert_eq!(undo(&unpaid, 895).len(), 2);
    }

    #[test]
    fn numbers_only_grow() {
        assert_eq!(next_number(0, 50), 50);
        assert_eq!(next_number(60, 50), 61);
    }
}
