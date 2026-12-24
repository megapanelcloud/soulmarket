//! The small copy of the item that floats above a shop's chest. It is a display entity: nothing
//! can be taken from it.

use soulshale_plugin::{BlockPos, DataHolder, Key, Result, Uuid, Vec3};

use crate::item::Item;
use crate::logic::shop::Shop;
use crate::world::{View, add};

/// The data of a display entity: the sign it belongs to.
pub const SIGN_DATA: &str = "soulmarket:sign";

fn uuid_of(shop: &Shop) -> Option<Uuid> {
    u128::from_str_radix(shop.display.as_deref()?, 16)
        .ok()
        .map(Uuid::from_u128)
}

/// Shows the item above the container, when there is air. Returns the entity.
pub fn create(view: &View<'_>, sign: BlockPos, shop: &Shop, item: &Item) -> Result<Option<String>> {
    let Some(offset) = shop.container else {
        return Ok(None);
    };
    let container = add(sign, offset);
    let above = view.block(add(container, (0, 1, 0)));
    if !matches!(above.key.as_str(), "minecraft:air" | "minecraft:cave_air") {
        return Ok(None);
    }
    let at = Vec3 {
        x: f64::from(container.x) + 0.5,
        y: f64::from(container.y) + 1.2,
        z: f64::from(container.z) + 0.5,
    };
    let nbt = format!(
        "{{item:{},item_display:\"ground\",billboard:\"vertical\",view_range:0.5f,\
         Tags:[\"soulmarket\"]}}",
        item.snbt()?
    );
    let kind = Key::of("minecraft:item_display")?;
    let world = view.ctx.world(view.world);
    let entity = world.spawn(kind, at, 0.0, 0.0, &nbt)?;
    view.ctx.entity(entity).put_data(
        SIGN_DATA,
        format!("{} {} {}", sign.x, sign.y, sign.z),
    )?;
    Ok(Some(format!("{:032x}", entity.to_u128())))
}

/// Takes the shown item away, when it is there.
pub fn remove(view: &View<'_>, shop: &Shop) {
    if let Some(entity) = uuid_of(shop) {
        // In an unloaded chunk it stays until the chunk loads and its sign is looked for.
        let _ = view.ctx.entity(entity).remove();
    }
}

/// Removes a display entity whose shop is gone or shows another one by now.
pub fn check(view: &View<'_>, entity: Uuid) -> Result<()> {
    let Some(data) = view.ctx.entity(entity).get_data::<String>(SIGN_DATA)? else {
        return Ok(());
    };
    let mut numbers = data.split(' ').map(str::parse::<i32>);
    let (Some(Ok(x)), Some(Ok(y)), Some(Ok(z))) = (numbers.next(), numbers.next(), numbers.next())
    else {
        return view.ctx.entity(entity).remove();
    };
    let pos = BlockPos { x, y, z };
    if !view
        .ctx
        .world(view.world)
        .is_chunk_loaded(x >> 4, z >> 4)?
    {
        return Ok(());
    }
    let ours = format!("{:032x}", entity.to_u128());
    let wanted = view
        .shop_at(pos)
        .is_some_and(|f| f.shop.display.as_deref() == Some(&ours));
    if wanted {
        Ok(())
    } else {
        view.ctx.entity(entity).remove()
    }
}
