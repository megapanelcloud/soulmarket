//! The stacks of the shop menu.

use soulshale_plugin::{Component, Decoration, ItemMeta, ItemStack, Result, Uuid};

use super::info::{BUY, CLOSE, ITEM, SELL};
use crate::config::{Settings, Sneak};
use crate::economy;
use crate::events::owns;
use crate::inventory::Contents;
use crate::item::Item;
use crate::logic::block;
use crate::logic::money;
use crate::logic::shop::{Owner, Shop};
use crate::logic::trade::{Side, total};
use crate::permissions as node;
use crate::shops::owner_name;
use crate::state::State;
use crate::texts::{Tone, color, local};
use crate::world::{Found, View, add};

const INFO: u32 = 4;
const SIZE: u32 = 27;

/// A line of a tooltip: not italic, in one of the plugin's colors.
fn line(settings: &Settings, tone: Tone, key: &str, args: &[&str]) -> Component {
    Component::text(local(settings, key, args))
        .color(color(settings, tone))
        .decoration(Decoration::Italic, false)
}

fn button(kind: &str, name: Component, lore: Vec<Component>) -> Result<ItemStack> {
    let stack = ItemStack::of(kind, 1)?;
    stack.apply(&ItemMeta::new().name(name).lore(lore))?;
    Ok(stack)
}

/// The quiet frame around everything.
fn frame() -> Result<ItemStack> {
    let stack = ItemStack::of("minecraft:gray_stained_glass_pane", 1)?;
    let hidden = ItemMeta::new().component("tooltip_display", "{hide_tooltip:true}");
    stack.apply(&hidden)?;
    Ok(stack)
}

/// What the shop has in stock and room for; `None` for an endless shop.
fn levels(view: &View<'_>, found: &Found, item: &Item) -> Result<Option<(u32, u32)>> {
    let Some(offset) = found
        .shop
        .container
        .filter(|_| found.shop.owner != Owner::Admin)
    else {
        return Ok(None);
    };
    let at = add(found.pos, offset);
    let chest = Contents::block(view.ctx, view.world, at)?;
    let room = if block::nests(&view.block(at).key, &item.key) {
        0
    } else {
        chest.room(item)
    };
    Ok(Some((chest.count(item), room)))
}

fn info(
    settings: &Settings,
    shop: &Shop,
    levels: Option<(u32, u32)>,
    owner: bool,
) -> Result<ItemStack> {
    let name = match shop.owner {
        // The admin shop's name says what it is.
        Owner::Admin => Component::text(owner_name(settings, shop))
            .color(color(settings, Tone::Accent))
            .decoration(Decoration::Italic, false),
        Owner::Player { .. } => line(
            settings,
            Tone::Accent,
            "menu.shop_of",
            &[owner_name(settings, shop)],
        ),
    };
    let mut lore = vec![line(
        settings,
        Tone::Plain,
        "menu.per_click",
        &[&shop.quantity.to_string()],
    )];
    match levels {
        None => lore.push(line(settings, Tone::Plain, "menu.endless", &[])),
        Some((stock, room)) => {
            if shop.buy.is_some() {
                lore.push(line(
                    settings,
                    Tone::Plain,
                    "menu.stock",
                    &[&stock.to_string()],
                ));
            }
            if shop.sell.is_some() {
                lore.push(line(
                    settings,
                    Tone::Plain,
                    "menu.room",
                    &[&room.to_string()],
                ));
            }
        }
    }
    if owner {
        lore.push(line(settings, Tone::Value, "menu.owner_hint", &[]));
    }
    button("minecraft:oak_sign", name, lore)
}

/// The price of an amount as a text.
fn price(shop: &Shop, side: Side, amount: u32) -> Option<String> {
    let cents = match side {
        Side::Buy => shop.buy?,
        Side::Sell => shop.sell?,
    };
    let all = total(side, cents, shop.quantity, amount, economy::step())?;
    Some(if all == 0 {
        money::FREE.to_owned()
    } else {
        economy::format(all)
    })
}

/// The button of one side, or a grey one that says the shop does not do this.
fn side_button(settings: &Settings, shop: &Shop, side: Side, player: Uuid) -> Result<ItemStack> {
    let (kind, verb, permission) = match side {
        Side::Buy => ("minecraft:lime_dye", "buy", node::BUY),
        Side::Sell => ("minecraft:gold_ingot", "sell", node::SELL),
    };
    let Some(cost) = price(shop, side, shop.quantity) else {
        let name = line(settings, Tone::Plain, &format!("menu.no_{verb}"), &[]);
        return button("minecraft:gray_dye", name, Vec::new());
    };
    if !node::has(player, permission) {
        let name = line(settings, Tone::Bad, &format!("menu.may_not_{verb}"), &[]);
        return button("minecraft:gray_dye", name, Vec::new());
    }
    let tone = match side {
        Side::Buy => Tone::Good,
        Side::Sell => Tone::Accent,
    };
    let amount = shop.quantity.to_string();
    let name = line(settings, tone, &format!("menu.{verb}"), &[&amount]);
    let mut lore = vec![
        line(
            settings,
            Tone::Value,
            &format!("menu.{verb}_price"),
            &[&cost],
        ),
        line(settings, Tone::Plain, "menu.click", &[]),
    ];
    match settings.trade.sneak {
        Sneak::Stack => lore.push(line(settings, Tone::Plain, "menu.shift_stack", &[])),
        Sneak::Everything => lore.push(line(settings, Tone::Plain, "menu.shift_everything", &[])),
        Sneak::Off => {}
    }
    button(kind, name, lore)
}

/// Every slot of the menu.
pub fn all(
    state: &State,
    view: &View<'_>,
    found: &Found,
    player: Uuid,
) -> Result<Vec<(u32, ItemStack)>> {
    let settings = state.settings_for(player);
    let shop = &found.shop;
    let item = shop.item.as_deref().map(Item::parse).transpose()?;
    let owner = owns(found, player);
    let levels = match &item {
        Some(item) => levels(view, found, item)?,
        None => None,
    };
    let mut slots = Vec::with_capacity(SIZE as usize);
    for slot in 0..SIZE {
        let stack = match slot {
            INFO => info(&settings, shop, levels, owner)?,
            ITEM => match &item {
                Some(item) => item.template.try_clone()?,
                None => continue,
            },
            BUY if !owner => side_button(&settings, shop, Side::Buy, player)?,
            SELL if !owner => side_button(&settings, shop, Side::Sell, player)?,
            CLOSE => {
                let name = line(&settings, Tone::Bad, "menu.close", &[]);
                button("minecraft:barrier", name, Vec::new())?
            }
            _ => frame()?,
        };
        slots.push((slot, stack));
    }
    Ok(slots)
}
