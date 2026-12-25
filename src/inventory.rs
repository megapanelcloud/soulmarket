//! Slots of a player or a container block, read once and written slot by slot.

use soulshale_plugin::abi::inventories::{Holder, holder};
use soulshale_plugin::abi::{self, item_stack};
use soulshale_plugin::{BlockPos, Ctx, ItemStack, Result, Uuid, WorldHandle, raw};

use crate::item::Item;
use crate::logic::slots::{self, Slot};

/// The hotbar and the three rows of a player.
const PLAYER_SLOTS: u32 = 36;

fn record(kind: u32, entity: Uuid, world: WorldHandle, pos: BlockPos) -> Holder {
    Holder {
        size: abi::size_of::<Holder>(),
        kind,
        entity,
        pos,
        world,
        container: 0,
    }
}

/// The stacks of a holder as they were when read.
#[derive(Debug)]
pub struct Contents {
    holder: Holder,
    stacks: Vec<ItemStack>,
}

impl Contents {
    pub fn player(ctx: &Ctx<'_>, player: Uuid) -> Result<Contents> {
        let none = WorldHandle {
            index: 0,
            generation: 0,
        };
        let at = BlockPos { x: 0, y: 0, z: 0 };
        Contents::read(ctx, record(holder::ENTITY, player, none, at), PLAYER_SLOTS)
    }

    /// The container at a place; a double chest is one.
    pub fn block(ctx: &Ctx<'_>, world: WorldHandle, pos: BlockPos) -> Result<Contents> {
        let holder = record(holder::BLOCK, Uuid::from_u128(0), world, pos);
        let size = raw::inventories::holder_size(ctx, &holder)?;
        Contents::read(ctx, holder, size)
    }

    fn read(ctx: &Ctx<'_>, holder: Holder, size: u32) -> Result<Contents> {
        let mut handles = vec![item_stack::EMPTY; size as usize];
        raw::inventories::slots(ctx, &holder, 0, &mut handles)?;
        let stacks = handles.into_iter().map(ItemStack::from_handle).collect();
        Ok(Contents { holder, stacks })
    }

    /// The same holder, read again.
    pub fn reread(&self, ctx: &Ctx<'_>) -> Result<Contents> {
        match self.holder.kind {
            holder::BLOCK => Contents::block(ctx, self.holder.world, self.holder.pos),
            _ => Contents::read(ctx, self.holder, PLAYER_SLOTS),
        }
    }

    /// The first stack, for a sign that asks what the chest holds.
    pub fn first(&self) -> Option<&ItemStack> {
        self.stacks.iter().find(|s| !s.is_empty())
    }

    /// The slots as far as `item` is concerned.
    pub fn view(&self, item: &Item) -> Vec<Slot> {
        self.stacks
            .iter()
            .map(|stack| {
                if stack.is_empty() {
                    Slot::Empty
                } else if item.is(stack) {
                    Slot::Match(stack.count().unwrap_or(0))
                } else {
                    Slot::Other
                }
            })
            .collect()
    }

    pub fn count(&self, item: &Item) -> u32 {
        slots::count(&self.view(item))
    }

    pub fn room(&self, item: &Item) -> u32 {
        slots::room(&self.view(item), item.max_stack)
    }

    /// Writes the new counts of slots of `item`.
    pub fn write(&self, ctx: &Ctx<'_>, item: &Item, changes: &[(usize, u32)]) -> Result<()> {
        for &(slot, count) in changes {
            let stack = item.template.try_clone()?;
            stack.set_count(count)?;
            let handle = if count == 0 {
                item_stack::EMPTY
            } else {
                stack.handle()
            };
            self.set(ctx, slot, handle)?;
        }
        Ok(())
    }

    /// Puts the changed slots back to what was read.
    pub fn restore(&self, ctx: &Ctx<'_>, changes: &[(usize, u32)]) {
        for &(slot, _) in changes {
            let Some(stack) = self.stacks.get(slot) else {
                continue;
            };
            if let Err(e) = self.set(ctx, slot, stack.handle()) {
                soulshale_plugin::error!("slot {slot} could not be put back: {e}");
            }
        }
    }

    fn set(&self, ctx: &Ctx<'_>, slot: usize, stack: abi::ItemStack) -> Result<()> {
        let slot = u32::try_from(slot).unwrap_or(u32::MAX);
        raw::inventories::set_slots(ctx, &self.holder, slot, &[stack])
    }
}
