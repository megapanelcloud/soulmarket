//! Where the blocks around a sign and the two halves of a double chest are.

/// An offset from a block.
pub type Offset = (i32, i32, i32);

pub const DOWN: Offset = (0, -1, 0);
pub const UP: Offset = (0, 1, 0);
pub const NORTH: Offset = (0, 0, -1);
pub const SOUTH: Offset = (0, 0, 1);
pub const WEST: Offset = (-1, 0, 0);
pub const EAST: Offset = (1, 0, 0);

/// The six neighbors, in the order a sign looks for its container.
pub const AROUND: [Offset; 6] = [DOWN, UP, EAST, NORTH, WEST, SOUTH];

/// The direction a `facing` property names.
pub fn direction(facing: &str) -> Option<Offset> {
    Some(match facing {
        "north" => NORTH,
        "south" => SOUTH,
        "east" => EAST,
        "west" => WEST,
        "up" => UP,
        "down" => DOWN,
        _ => return None,
    })
}

pub fn opposite((x, y, z): Offset) -> Offset {
    (-x, -y, -z)
}

/// Where the other half of a chest is, from its `facing` and `type` properties.
pub fn partner(facing: &str, kind: &str) -> Option<Offset> {
    let (x, y, z) = direction(facing)?;
    if y != 0 {
        return None;
    }
    // Clockwise seen from above.
    let right = (-z, 0, x);
    match kind {
        "left" => Some(right),
        "right" => Some(opposite(right)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_point_at_each_other() {
        assert_eq!(partner("north", "left"), Some(EAST));
        assert_eq!(partner("north", "right"), Some(WEST));
        assert_eq!(partner("east", "left"), Some(SOUTH));
        assert_eq!(partner("south", "left"), Some(WEST));
        assert_eq!(partner("west", "left"), Some(NORTH));
        assert_eq!(partner("north", "single"), None);
        assert_eq!(partner("up", "left"), None);
    }
}
