//! The connection to what happens in the game.

mod blocks;
mod clicks;
mod create;
mod locks;
mod machines;
mod players;
mod reconnect;
mod restock;
mod sign;

pub use clicks::owns;
pub use create::shop_limit;

use soulshale_plugin::{Concurrent, Load, Priority, Result, event};

use crate::SoulMarket;
use crate::menus;

pub fn register(load: &mut Load<SoulMarket, Concurrent>) -> Result<()> {
    register_players(load)?;
    register_blocks(load)?;
    register_menus(load)
}

fn register_players(load: &mut Load<SoulMarket, Concurrent>) -> Result<()> {
    // Region plugins decide first, so nobody trades or builds where they may not.
    load.on::<event::PlayerInteract>()
        .priority(Priority::HIGH)
        .ignore_cancelled()
        .handle(|p, ctx, e| clicks::on_interact(&p.0, ctx, e))?;
    load.on::<event::SignChange>()
        .priority(Priority::HIGH)
        .ignore_cancelled()
        .handle(|p, ctx, e| sign::on_sign_change(&p.0, ctx, e))?;
    // Sent as a player joins and on every change.
    load.on::<event::PlayerClientOptions>().handle(|p, _, e| {
        p.0.set_locale(e.player(), e.locale());
        Ok(())
    })?;
    load.on::<event::PlayerJoin>()
        .handle(|p, _, e| players::on_join(&p.0, e.player()))?;
    load.on::<event::PlayerLeave>().handle(|p, _, e| {
        p.0.forget(e.player());
        Ok(())
    })?;
    load.on::<event::EntitiesLoad>()
        .handle(|p, ctx, e| players::on_entities(&p.0, ctx, e))?;
    Ok(())
}

/// The protection of signs and containers.
fn register_blocks(load: &mut Load<SoulMarket, Concurrent>) -> Result<()> {
    load.on_custom("lockblock:protect")?
        .handle(|p, ctx, e| locks::on_protect(&p.0, ctx, e))?;
    load.on::<event::BlockBreak>()
        .priority(Priority::HIGH)
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| blocks::on_break(&p.0, ctx, e))?;
    load.on::<event::BlockPlace>()
        .priority(Priority::HIGH)
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| blocks::on_place(&p.0, ctx, e))?;
    load.on::<event::EntityExplode>()
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| machines::on_explode(&p.0, ctx, e))?;
    load.on::<event::BlockPiston>()
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| machines::on_piston(&p.0, ctx, e))?;
    load.on::<event::BlockBurn>()
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| machines::on_burn(&p.0, ctx, e))?;
    load.on::<event::EntityChangeBlock>()
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| machines::on_change_block(&p.0, ctx, e))?;
    load.on::<event::InventoryMoveItem>()
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| machines::on_move_item(&p.0, ctx, e))?;
    Ok(())
}

fn register_menus(load: &mut Load<SoulMarket, Concurrent>) -> Result<()> {
    load.on::<event::InventoryClick>()
        .handle(|p, ctx, e| menus::info::on_click(&p.0, ctx, e))?;
    load.on::<event::InventoryDrag>().handle(|p, _, e| {
        menus::info::on_drag(&p.0, e);
        Ok(())
    })?;
    load.on::<event::InventoryClose>()
        .nested()
        .handle(|p, _, e| {
            menus::info::on_close(&p.0, e);
            restock::on_close(&p.0, e)
        })?;
    Ok(())
}
