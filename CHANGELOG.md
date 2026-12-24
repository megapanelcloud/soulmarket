# Changelog

## 0.1.1

Update from 0.1.0 by replacing the package; shops and `config.toml` stay. An existing `config.toml` does
not list the new settings `[logging] trades` and `[colors] sign-glow`; both are on.

### Fixed

- A shop whose chest was broken could move on to a neighbouring chest and sell another player's items.
  Every trade now also checks that the owner may still use the chest.
- Breaking a shop's sign and support at once could pay the fee back twice.
- A chest put back on a shop's spot is taken over again; its owner hears when a shop loses its chest.
- A damaged `accounts.json` no longer stops the plugin and with it the protection of all shops.
- Shulker boxes can no longer be traded into shulker boxes.
- `blocked-items` now also stops shops that existed before.
- Fee refunds come from the account that got the fee, and a refund that cannot be paid waits.
- `/shopinfo` asks protection plugins before it shows a shop.
- Signs show the stock again after hoppers moved items.
- The journal of trades no longer grows until the next restart.

### Added

- A server log line for every purchase, sale and removed shop (`[logging] trades`).
- A warning when `tax.account` names no known player.
- Menus and item names in each player's language.
- Darker sign colors with glowing letters.

## 0.1.0

First release: a native port of ChestShop 3.12.2 for Soulshale.

- Shops made of a chest, barrel or shulker box and a sign, buying and selling by click
- Exact items including names, enchantments and contents; `?` takes the item from the chest
- Admin shops, taxes, creation fees, limits and permissions
- Protection of signs and chests; works next to LockBlock
- A view of each shop, `/shopinfo`, `/iteminfo`, `/market`
- Owner messages, also for the time away
- A journal that returns money of trades a killed server did not save
- Placeholders, English and German texts
