//! Whether a shop's owner may still use its container, and how `LockBlock` is asked and tells.

/// What protections say about a shop's container now.
#[derive(Clone, Copy, Debug)]
pub struct Answers {
    pub owner_online: bool,
    /// The protection service lets the owner use it.
    pub service: bool,
    /// `LockBlock` lets the owner use it; it can only say so for a player who is online.
    pub lock: bool,
    /// `LockBlock` keeps somebody out of it.
    pub locked: bool,
    /// It did so already when the owner could last be asked.
    pub locked_before: bool,
    /// Whether the owner is the one who locked it, when that was seen.
    pub claimed_by_owner: Option<bool>,
}

impl Answers {
    /// Whether the shop may trade. `LockBlock` cannot be asked about an owner who is away: a
    /// lock then counts as theirs when they made it, or, if nobody saw who did, when it was
    /// there before.
    pub fn allowed(self) -> bool {
        self.service
            && if self.owner_online {
                self.lock
            } else {
                !self.locked || self.claimed_by_owner.unwrap_or(self.locked_before)
            }
    }
}

/// The text of `lockblock:check`; `player` is 32 hex digits or `-` for anybody.
pub fn question(player: &str, x: i32, y: i32, z: i32, world: &str) -> String {
    let player = match player.len() {
        32 => [(0, 8), (8, 12), (12, 16), (16, 20), (20, 32)]
            .map(|(from, to)| player.get(from..to).unwrap_or_default())
            .join("-"),
        _ => player.to_owned(),
    };
    format!("{player} {x} {y} {z} {world}")
}

/// What `lockblock:protect` tells: the player as 32 hex digits, the block and its world.
pub fn read(text: &str) -> Option<(String, (i32, i32, i32), &str)> {
    let mut words = text.splitn(5, ' ');
    let player: String = words.next()?.chars().filter(|&c| c != '-').collect();
    if player.len() != 32 || !player.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut number = || words.next()?.parse().ok();
    let pos = (number()?, number()?, number()?);
    let world = words.next().filter(|w| !w.is_empty())?;
    Some((player.to_ascii_lowercase(), pos, world))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn away(locked: bool, locked_before: bool) -> Answers {
        Answers {
            owner_online: false,
            service: true,
            // What LockBlock says about somebody who is not there.
            lock: !locked,
            locked,
            locked_before,
            claimed_by_owner: None,
        }
    }

    #[test]
    fn a_shop_of_an_absent_owner_stops_at_a_new_lock() {
        assert!(away(false, false).allowed());
        assert!(away(false, true).allowed());
        assert!(away(true, true).allowed());
        assert!(!away(true, false).allowed());
    }

    #[test]
    fn the_one_who_locked_counts_for_an_absent_owner() {
        let by = |owner, locked_before| Answers {
            claimed_by_owner: Some(owner),
            ..away(true, locked_before)
        };
        assert!(by(true, false).allowed());
        // Somebody else's lock, also when the owner could use it once.
        assert!(!by(false, true).allowed());
    }

    #[test]
    fn a_present_owner_and_the_protection_service_decide() {
        let here = |lock| Answers {
            owner_online: true,
            lock,
            ..away(true, true)
        };
        assert!(here(true).allowed());
        assert!(!here(false).allowed());
        let refused = Answers {
            service: false,
            ..here(true)
        };
        assert!(!refused.allowed());
    }

    #[test]
    fn lockblock_is_asked_and_read() {
        let id = "0123456789abcdef0123456789abcdef";
        let text = question(id, 1, -64, 3, "minecraft:overworld");
        assert_eq!(
            text,
            "01234567-89ab-cdef-0123-456789abcdef 1 -64 3 minecraft:overworld"
        );
        assert_eq!(
            read(&text),
            Some((id.to_owned(), (1, -64, 3), "minecraft:overworld"))
        );
        assert_eq!(question("-", 0, 0, 0, "w"), "- 0 0 0 w");
        for wrong in ["", "- 1 2 3 w", "x 1 2 3 w", &format!("{id} 1 2 w")] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
