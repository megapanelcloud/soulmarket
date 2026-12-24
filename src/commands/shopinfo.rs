//! `/shopinfo`: opens the view of the shop the player looks at.

use std::sync::Arc;

use soulshale_plugin::abi::worlds::{ray_hit, raytrace_flag};
use soulshale_plugin::services::{self, Action};
use soulshale_plugin::{BlockPos, Ctx, Invocation, Player, Result, Uuid, Vec3, World, WorldHandle};

use crate::menus;
use crate::state::State;
use crate::texts::{Tone, tell};
use crate::world::{add, holds};

/// How far a player can look at a block, in blocks.
const REACH: f64 = 6.0;

pub fn run(state: &Arc<State>, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let Some(player) = super::player(state, inv)? else {
        return Ok(0);
    };
    let settings = state.settings();
    let Some((world, pos)) = looked_at(ctx, player)? else {
        tell(&settings, player, Tone::Bad, "info.no_shop", []);
        return Ok(0);
    };
    let view = state.view(ctx, world);
    let found = view.shop_at(pos).or_else(|| {
        let halves = view.halves(pos);
        view.shops_touching(pos).into_iter().find(|f| {
            f.shop
                .container
                .is_some_and(|o| holds(&halves, add(f.pos, o)))
        })
    });
    match found {
        // A click on the sign asks protection plugins through its event; the command asks here.
        Some(found) if !services::may(Some(player), Action::Interact, World(world), found.pos)? => {
            tell(&settings, player, Tone::Bad, "info.protected", []);
            Ok(0)
        }
        Some(found) if found.shop.item.is_some() => {
            menus::info::open_later(state, world, found.pos, player)?;
            Ok(1)
        }
        Some(_) => {
            tell(&settings, player, Tone::Bad, "trade.pending", []);
            Ok(0)
        }
        None => {
            tell(&settings, player, Tone::Bad, "info.no_shop", []);
            Ok(0)
        }
    }
}

/// The block a player looks at.
fn looked_at(ctx: &Ctx<'_>, player: Uuid) -> Result<Option<(WorldHandle, BlockPos)>> {
    let place = Player::new(player).position()?;
    let direction = direction(place.yaw, place.pitch);
    let to = Vec3 {
        x: direction.x.mul_add(REACH, place.eye.x),
        y: direction.y.mul_add(REACH, place.eye.y),
        z: direction.z.mul_add(REACH, place.eye.z),
    };
    let hit = ctx.world(place.world).raytrace(
        place.eye,
        to,
        raytrace_flag::BLOCKS | raytrace_flag::OUTLINE,
        player,
    )?;
    Ok((hit.kind == ray_hit::BLOCK).then_some((place.world, hit.block)))
}

/// The unit vector of a view.
fn direction(yaw: f32, pitch: f32) -> Vec3 {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    Vec3 {
        x: -yaw.sin() * pitch.cos(),
        y: -pitch.sin(),
        z: yaw.cos() * pitch.cos(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_point_where_players_look() {
        let near = |v: Vec3, x: f64, y: f64, z: f64| {
            (v.x - x).abs() < 1e-9 && (v.y - y).abs() < 1e-9 && (v.z - z).abs() < 1e-9
        };
        assert!(near(direction(0.0, 0.0), 0.0, 0.0, 1.0), "south");
        assert!(near(direction(90.0, 0.0), -1.0, 0.0, 0.0), "west");
        assert!(near(direction(0.0, 90.0), 0.0, -1.0, 0.0), "down");
    }
}
