//! The server log of what happened at shops, so an operator can settle a dispute.

use soulshale_plugin::{BlockPos, Player, Uuid, WorldHandle, info};

use crate::economy;
use crate::logic::shop::Shop;
use crate::logic::trade::Side;
use crate::shops::owner_name;
use crate::state::{State, dimension};

/// One trade: who, how much of what, with whom, for how much and where.
pub struct Deal<'a> {
    pub client: Uuid,
    pub side: Side,
    pub amount: u32,
    pub item: &'a str,
    pub total: i64,
    pub tax: i64,
}

fn name(player: Uuid) -> String {
    Player::new(player)
        .name()
        .unwrap_or_else(|_| economy::id(player))
}

fn place(world: WorldHandle, pos: BlockPos) -> String {
    let world = dimension(world).unwrap_or_default();
    format!("{world} {} {} {}", pos.x, pos.y, pos.z)
}

pub fn trade(state: &State, world: WorldHandle, pos: BlockPos, shop: &Shop, deal: &Deal<'_>) {
    let settings = state.settings();
    if !settings.logging.trades {
        return;
    }
    let (verb, with) = match deal.side {
        Side::Buy => ("bought", "from"),
        Side::Sell => ("sold", "to"),
    };
    let tax = match deal.tax {
        0 => String::new(),
        tax => format!(" (tax {})", economy::format(tax)),
    };
    info!(
        "{} {verb} {} x {} {with} {} for {}{tax} at {}",
        name(deal.client),
        deal.amount,
        deal.item,
        owner_name(&settings, shop),
        economy::format(deal.total),
        place(world, pos),
    );
}

pub fn removed(state: &State, world: WorldHandle, pos: BlockPos, shop: &Shop, by: Uuid) {
    let settings = state.settings();
    if settings.logging.trades {
        info!(
            "{} removed the shop of {} at {}",
            name(by),
            owner_name(&settings, shop),
            place(world, pos),
        );
    }
}
