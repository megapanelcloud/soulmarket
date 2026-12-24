//! What a block's state says about its place in a shop.

use super::chest::{self, Offset};

/// How a sign hangs or stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Standing,
    /// On the side of a block; the offset points at it.
    Wall(Offset),
    Hanging,
    /// Under a bracket: it hangs from one of the two sides.
    WallHanging(Offset, Offset),
}

impl Sign {
    /// The blocks whose removal takes the sign along.
    pub fn supports(self) -> Vec<Offset> {
        match self {
            Sign::Standing => vec![chest::DOWN],
            Sign::Wall(at) => vec![at],
            Sign::Hanging => vec![chest::UP],
            Sign::WallHanging(a, b) => vec![a, b],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// The block's key, e.g. `minecraft:chest`.
    pub key: String,
    pub sign: Option<Sign>,
    /// Where the other half of a double chest is.
    pub partner: Option<Offset>,
}

/// Reads `minecraft:oak_wall_sign[facing=north,waterlogged=false]`.
pub fn read(state: &str) -> Block {
    let (key, properties) = match state.split_once('[') {
        Some((key, rest)) => (key, rest.trim_end_matches(']')),
        None => (state, ""),
    };
    let property = |name: &str| {
        properties
            .split(',')
            .filter_map(|p| p.split_once('='))
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v)
    };
    let facing = property("facing").unwrap_or_default();
    let towards = chest::direction(facing).map(chest::opposite);
    let sign = if key.ends_with("_wall_hanging_sign") {
        towards.map(|(x, _, z)| Sign::WallHanging((-z, 0, x), (z, 0, -x)))
    } else if key.ends_with("_hanging_sign") {
        Some(Sign::Hanging)
    } else if key.ends_with("_wall_sign") {
        towards.map(Sign::Wall)
    } else if key.ends_with("_sign") {
        Some(Sign::Standing)
    } else {
        None
    };
    let partner = property("type").and_then(|kind| chest::partner(facing, kind));
    Block {
        key: key.to_owned(),
        sign,
        partner,
    }
}

/// Whether putting the item into the container would nest shulker boxes, which the game never
/// allows.
pub fn nests(container: &str, item: &str) -> bool {
    container.ends_with("shulker_box") && item.ends_with("shulker_box")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_know_what_holds_them() {
        let wall = read("minecraft:oak_wall_sign[facing=north,waterlogged=false]");
        assert_eq!(wall.sign, Some(Sign::Wall(chest::SOUTH)));
        let standing = read("minecraft:oak_sign[rotation=0]");
        assert_eq!(standing.sign.map(Sign::supports), Some(vec![chest::DOWN]));
        let bracket = read("minecraft:oak_wall_hanging_sign[facing=north]");
        assert_eq!(
            bracket.sign.map(Sign::supports),
            Some(vec![chest::WEST, chest::EAST])
        );
        assert_eq!(read("minecraft:stone").sign, None);
    }

    #[test]
    fn shulker_boxes_do_not_nest() {
        assert!(nests("minecraft:shulker_box", "minecraft:red_shulker_box"));
        assert!(!nests("minecraft:chest", "minecraft:red_shulker_box"));
        assert!(!nests("minecraft:lime_shulker_box", "minecraft:diamond"));
    }

    #[test]
    fn double_chests_know_their_other_half() {
        let chest = read("minecraft:chest[facing=north,type=left,waterlogged=false]");
        assert_eq!(chest.key, "minecraft:chest");
        assert_eq!(chest.partner, Some(chest::EAST));
        assert_eq!(read("minecraft:barrel[facing=up,open=false]").partner, None);
    }
}
