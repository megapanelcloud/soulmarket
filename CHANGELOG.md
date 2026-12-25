# Changelog

> [!WARNING]
> **Use 0.1.2 or later.** 0.1.0 and 0.1.1 were never released publicly and have faults that can cost
> players items or money. Their tags are kept for the history only: do not build or run them.

## 0.1.4

Update from 0.1.3 by replacing the package and restarting; shops and `config.toml` stay.

### Fixed

- A shop for an item with very much data, such as a full book or a shulker box of books, was gone after
  the next restart and left its chest unprotected. Such an item is now refused with a message. Shops
  already lost this way are plain signs; make them again with another item.
- An item that another plugin gave a player during a payment could be overwritten by the trade.
- One refused amount, such as a tax to take back from an account without money, held back the rest of a
  refund.
- A full tax account was reported as the shop owner's or the player's account, or as too little money for
  a creation fee.
- Shop menus stayed open when the plugin was reloaded or disabled, and their symbols could be taken as
  items.
- A data folder that turns read-only while the server runs now pauses trading and new shops.
- The Linux package also runs on older distributions (glibc 2.28).

## 0.1.3

Update from 0.1.2 by replacing the package; shops and `config.toml` stay.

### Changed

- While the trade journal cannot be written (a full disk, or a data folder without write rights at the
  start), SoulMarket still loads and protects shops; trading and new shops are paused with a message until
  it can be written. A folder that turns read-only while the server runs does not pause trading: see
  "Good to know" in the README.
- Saved player data that cannot be read is looked at less and less often, up to once a minute.

### Fixed

- A refund could be paid again after every restart while the trade journal could not be written.
- Money of a trade that did not happen, and that could not be paid back at once, stays due until it is
  paid.
- A fee still to be paid back, which could not be noted in the journal, is written there when the server
  stops.
- The message and README for a locked chest under LockBlock's `connect-containers`, and the README on
  locks of a group.

## 0.1.2

Update from 0.1.1 by replacing the package; shops and `config.toml` stay. **Needs Soulshale
0.1.0-beta.39.** For locked chests use LockBlock 1.2.0.

### Changed

- Only the owner of a lock makes a shop on a locked chest, not a member of it.
- While a shop's owner is away, the lock decides by the UUID on its sign, no longer by what was seen
  earlier. A refused owner is told at the next join.

### Fixed

- A player removed from a lock could keep selling from the chest while offline.
- A member's shop could lock the owner of a chest out of it. The owner of the lock now always opens the
  chest and can break it or the shop sign.
- A server killed right after a trade could lose the items of it while the money stayed moved.
- Many hoppers cost much less time.
- A fee refund that cannot be paid is warned about once per start instead of at every join.
- A journal line written after a failed write could be lost.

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
