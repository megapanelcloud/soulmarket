//! Money through the server's economy service, in whole cents.

use soulshale_plugin::services::{Economy, Refusal};
use soulshale_plugin::{ErrorCode, Uuid};

use crate::logic::journal::Move;
use crate::logic::money::{self, Cents};

/// Why money did not move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The paying account has too little, or does not exist.
    Poor,
    /// The receiving account may not hold more.
    Full,
    Other,
}

pub fn available() -> bool {
    Economy::available()
}

/// The smallest amount of the economy.
pub fn step() -> Cents {
    money::step(Economy::fractional_digits().unwrap_or(2))
}

pub fn format(cents: Cents) -> String {
    Economy::format("", money::to_f64(cents)).unwrap_or_else(|_| money::text(cents))
}

/// What an account has; nothing for an account that does not exist.
pub fn balance(account: Uuid) -> Cents {
    known_balance(account).unwrap_or(0)
}

/// What an account has; `None` when the economy cannot say.
pub fn known_balance(account: Uuid) -> Option<Cents> {
    Economy::balance(account, "").ok().map(money::from_f64)
}

/// The account of a name as the move records write it.
pub fn id(account: Uuid) -> String {
    format!("{:032x}", account.to_u128())
}

pub fn uuid(id: &str) -> Option<Uuid> {
    u128::from_str_radix(id, 16).ok().map(Uuid::from_u128)
}

/// Makes sure money can go to an account.
pub fn open(account: Uuid) {
    if matches!(Economy::has_account(account), Ok(false))
        && let Err(e) = Economy::create_account(account)
    {
        soulshale_plugin::warn!("no account could be made for {}: {e}", id(account));
    }
}

/// Moves money; all of it or nothing.
pub fn apply(movement: &Move) -> Result<(), Failure> {
    let amount = money::to_f64(movement.cents);
    let account = |id: &Option<String>| id.as_deref().map(uuid);
    let done = match (account(&movement.from), account(&movement.to)) {
        _ if movement.cents <= 0 => return Ok(()),
        (Some(Some(from)), Some(Some(to))) => {
            open(to);
            Economy::transfer(from, to, "", amount)
        }
        (Some(Some(from)), None) => Economy::withdraw(from, "", amount),
        (None, Some(Some(to))) => {
            open(to);
            Economy::deposit(to, "", amount)
        }
        _ => return Err(Failure::Other),
    };
    match done {
        Ok(outcome) => match outcome.refused {
            None => Ok(()),
            Some(Refusal::InsufficientFunds | Refusal::NoAccount) => Err(Failure::Poor),
            Some(Refusal::Limit) => Err(Failure::Full),
            Some(Refusal::InvalidAmount | Refusal::Failed) => Err(Failure::Other),
        },
        Err(e) if e.code() == ErrorCode::NotFound => Err(Failure::Poor),
        Err(e) => {
            soulshale_plugin::error!("the economy plugin failed: {e}");
            Err(Failure::Other)
        }
    }
}

/// Runs moves in order; when one fails, the earlier ones are taken back.
pub fn apply_all(moves: &[Move]) -> Result<(), (usize, Failure)> {
    for (at, movement) in moves.iter().enumerate() {
        if let Err(why) = apply(movement) {
            undo(moves.get(..at).unwrap_or_default());
            return Err((at, why));
        }
    }
    Ok(())
}

/// Takes moves back, last first.
pub fn undo(moves: &[Move]) {
    for movement in moves.iter().rev() {
        let back = movement.reversed();
        if let Err(why) = apply(&back) {
            soulshale_plugin::error!("money could not be given back ({why:?}): {back:?}");
        }
    }
}
