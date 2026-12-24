//! The record that makes a trade survive a killed server.
//!
//! The server saves a player's inventory and the chest together, the economy plugin saves money
//! at once. So a trade is noted before its items move, and the number of the trade is put on the
//! trading player, to be saved with the inventory. After a crash, a noted trade whose number the
//! saved player does not carry did not happen to the items, and its money goes back.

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

/// A trade whose items are not known to be saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub number: i64,
    /// The player whose saved data tells whether the items moved.
    pub client: String,
    pub moves: Vec<Move>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Line {
    Open(Open),
    Done(i64),
}

pub fn line(entry: &Line) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string(entry)?;
    text.push('\n');
    Ok(text)
}

/// The trades of a journal file that are still open, oldest first. A line cut in half by a
/// crash is left out: nothing of its trade had happened to the items yet.
pub fn open_trades(text: &str) -> Vec<Open> {
    let mut open: Vec<Open> = Vec::new();
    for entry in text
        .lines()
        .filter_map(|l| serde_json::from_str::<Line>(l).ok())
    {
        match entry {
            Line::Open(trade) => open.push(trade),
            Line::Done(number) => open.retain(|t| t.number != number),
        }
    }
    open
}

/// Whether the items of a trade are saved: the client carries its number or a later one.
pub fn committed(trade: &Open, mark: Option<i64>) -> bool {
    mark.is_some_and(|mark| mark >= trade.number)
}

/// The moves that undo a trade, last first. Money given out of nothing is left alone: the
/// economy plugin holds it back until the items are saved and drops it itself, and taking it
/// again here would take it twice.
pub fn undo(trade: &Open) -> Vec<Move> {
    let paid = trade.moves.iter().filter(|m| m.from.is_some());
    paid.rev().map(Move::reversed).collect()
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
        }
    }

    #[test]
    fn done_trades_leave_the_journal() {
        let mut text = line(&Line::Open(trade(1))).unwrap();
        text += &line(&Line::Open(trade(2))).unwrap();
        text += &line(&Line::Done(1)).unwrap();
        text += "{\"Open\":{\"numb";
        assert_eq!(open_trades(&text), vec![trade(2)]);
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
        let undone = undo(&trade(1));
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
        assert_eq!(undo(&sale), Vec::new());
    }

    #[test]
    fn numbers_only_grow() {
        assert_eq!(next_number(0, 50), 50);
        assert_eq!(next_number(60, 50), 61);
    }
}
