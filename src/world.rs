//! The blocks around a shop, read through the context of the callback.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use soulshale_plugin::{BlockPos, BlockState, Ctx, DataHolder, WorldHandle};

use crate::logic::block::{self, Block};
use crate::logic::chest::{AROUND, Offset};
use crate::logic::shop::Shop;

/// The data of a shop on its sign.
pub const SHOP_DATA: &str = "soulmarket:shop";

/// What block states mean, kept after the first look.
#[derive(Debug, Default)]
pub struct Blocks(RwLock<HashMap<u32, Arc<Block>>>);

impl Blocks {
    pub fn of(&self, state: BlockState) -> Arc<Block> {
        let id = state.0;
        if let Some(block) = self.0.read().ok().and_then(|m| m.get(&id).cloned()) {
            return block;
        }
        let block = Arc::new(block::read(&state.text().unwrap_or_default()));
        if let Ok(mut map) = self.0.write() {
            map.insert(id, Arc::clone(&block));
        }
        block
    }
}

pub fn add(pos: BlockPos, (x, y, z): Offset) -> BlockPos {
    BlockPos {
        x: pos.x.saturating_add(x),
        y: pos.y.saturating_add(y),
        z: pos.z.saturating_add(z),
    }
}

/// Whether two positions are the same block.
pub fn same(a: BlockPos, b: BlockPos) -> bool {
    (a.x, a.y, a.z) == (b.x, b.y, b.z)
}

/// Whether a list of positions has one.
pub fn holds(list: &[BlockPos], pos: BlockPos) -> bool {
    list.iter().any(|&p| same(p, pos))
}

/// A shop sign that was found.
#[derive(Clone, Debug)]
pub struct Found {
    pub pos: BlockPos,
    pub sign: block::Sign,
    pub shop: Shop,
}

impl Found {
    /// Where the shop's container belongs; `None` for a shop without one.
    pub fn container(&self) -> Option<BlockPos> {
        self.shop.container.map(|offset| add(self.pos, offset))
    }
}

/// One world as a callback sees it.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub ctx: &'a Ctx<'a>,
    pub world: WorldHandle,
    pub blocks: &'a Blocks,
    pub max_quantity: u32,
}

impl View<'_> {
    /// The block at a place; an unloaded one is nothing.
    pub fn block(&self, pos: BlockPos) -> Arc<Block> {
        match self.ctx.world(self.world).block(pos) {
            Ok(state) if state.0 != soulshale_plugin::abi::block_state::NONE => {
                self.blocks.of(state)
            }
            _ => Arc::new(Block::default()),
        }
    }

    /// The shop on the sign at a place.
    pub fn shop_at(&self, pos: BlockPos) -> Option<Found> {
        let sign = self.block(pos).sign?;
        let data = self
            .ctx
            .world(self.world)
            .block_entity_at(pos)
            .get_data::<String>(SHOP_DATA)
            .ok()??;
        let shop = Shop::decode(&data, self.max_quantity)?;
        Some(Found { pos, sign, shop })
    }

    /// The block itself and, for a double chest, its other half.
    pub fn halves(&self, pos: BlockPos) -> Vec<BlockPos> {
        let block = self.block(pos);
        match block.partner {
            Some(offset) if self.block(add(pos, offset)).key == block.key => {
                vec![pos, add(pos, offset)]
            }
            _ => vec![pos],
        }
    }

    /// The shops a block is part of: their sign, what the sign hangs on, or their container.
    pub fn shops_touching(&self, pos: BlockPos) -> Vec<Found> {
        let halves = self.halves(pos);
        let mut found: Vec<Found> = Vec::new();
        for &half in &halves {
            let places = std::iter::once(half).chain(AROUND.map(|o| add(half, o)));
            for place in places {
                if found.iter().any(|f| same(f.pos, place)) {
                    continue;
                }
                let Some(shop) = self.shop_at(place) else {
                    continue;
                };
                let container = shop.shop.container.map(|o| add(place, o));
                let held = shop
                    .sign
                    .supports()
                    .iter()
                    .any(|&o| same(add(place, o), pos));
                if same(place, pos) || held || container.is_some_and(|c| holds(&halves, c)) {
                    found.push(shop);
                }
            }
        }
        found
    }

    /// The container a new sign belongs to: the block it hangs on, else one next to it.
    pub fn find_container(
        &self,
        sign_pos: BlockPos,
        sign: block::Sign,
        is_container: impl Fn(&str) -> bool,
    ) -> Option<Offset> {
        sign.supports()
            .into_iter()
            .chain(AROUND)
            .find(|&offset| is_container(&self.block(add(sign_pos, offset)).key))
    }
}
