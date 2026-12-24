//! The permission nodes.

use soulshale_plugin::{Concurrent, Load, PermissionDefault, Player, Result, Uuid};

use crate::SoulMarket;

pub const CREATE_BUY: &str = "soulmarket.create.buy";
pub const CREATE_SELL: &str = "soulmarket.create.sell";
pub const BUY: &str = "soulmarket.buy";
pub const SELL: &str = "soulmarket.sell";
pub const INFO: &str = "soulmarket.info";
pub const ITEMINFO: &str = "soulmarket.iteminfo";
pub const TOGGLE: &str = "soulmarket.toggle";
pub const ADMINSHOP: &str = "soulmarket.adminshop";
pub const OTHERS: &str = "soulmarket.others";
pub const NOFEE: &str = "soulmarket.nofee";
pub const NOTAX: &str = "soulmarket.notax";
pub const RELOAD: &str = "soulmarket.reload";
pub const UNLIMITED: &str = "soulmarket.limit.unlimited";

const ALL: &[(&str, PermissionDefault)] = &[
    (CREATE_BUY, PermissionDefault::True),
    (CREATE_SELL, PermissionDefault::True),
    (BUY, PermissionDefault::True),
    (SELL, PermissionDefault::True),
    (INFO, PermissionDefault::True),
    (ITEMINFO, PermissionDefault::True),
    (TOGGLE, PermissionDefault::True),
    (ADMINSHOP, PermissionDefault::Op),
    (OTHERS, PermissionDefault::Op),
    (NOFEE, PermissionDefault::Op),
    (NOTAX, PermissionDefault::Op),
    (RELOAD, PermissionDefault::Op),
    (UNLIMITED, PermissionDefault::Op),
];

/// The permission of a group of `[shops.limits]`.
pub fn limit_node(group: &str) -> String {
    format!("soulmarket.limit.{group}")
}

pub fn register<'a>(
    load: &mut Load<SoulMarket, Concurrent>,
    limit_groups: impl Iterator<Item = &'a String>,
) -> Result<()> {
    for (node, default) in ALL {
        load.permission(node, *default)?;
    }
    for group in limit_groups {
        let node = limit_node(group);
        if node != UNLIMITED {
            load.permission(&node, PermissionDefault::False)?;
        }
    }
    Ok(())
}

/// Whether a player has a node; `false` when nobody can say.
pub fn has(player: Uuid, node: &str) -> bool {
    Player::new(player).has_permission(node).unwrap_or(false)
}
