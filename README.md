<img src="docs/images/icon.png" width="96" alt="">

# SoulMarket

Player shops made of a chest and a sign on [Soulshale](https://github.com/hthoene/soulshale) servers.
Players buy and sell items with each other by clicking the sign. SoulMarket is a native port of the
Bukkit plugin [ChestShop](https://github.com/ChestShop-authors/ChestShop-3) by Acrobot and
contributors, and keeps its way of writing signs.

![A shop sign on a chest; the chat shows a purchase and a sale](docs/images/shop.png)

*Steve buys diamonds from Alice and sells them back.*

> [!TIP]
> **Need a Minecraft server?** Host your Soulshale server at [MegaPanel](https://megapanel.cloud/): free Soulshale package, plugins, console and backups in one panel.

> [!WARNING]
> **Protect your chests.** Anyone who may use a chest can make a shop on it. On a chest that no plugin
> protects, that shop locks the chest's owner out and counts its contents as the new shop owner's. Run a
> protection plugin, for example [LockBlock](https://github.com/megapanelcloud/lockblock), and have
> players lock their chests.

> [!IMPORTANT]
> Shops with prices need an **economy plugin**, for example
> [SoulBasics](https://github.com/megapanelcloud/soulbasics). Without one, SoulMarket says so and only free shops work.

- **Four lines make a shop.** Name, amount, prices, item. `?` takes the item from the chest, with its
  name and enchantments.
- **Buy and sell** by clicking; sneak to trade a whole stack. Partial trades when stock, money or room
  do not reach.
- **Exactly the item** that was offered: enchanted, renamed and filled items never pass for plain ones.
- **Protected**: sign and chest against breaking, explosions, pistons, fire, mobs, hoppers and hopper
  minecarts; nobody else opens the chest, joins a second chest to it or locks it. Every trade asks again
  whether the owner may still use the chest. Whoever owns a lock on the chest keeps access to it.
- **A view of each shop** with price, stock and buttons, for customers who open the chest or type
  `/shopinfo`.
- **Owners hear** what sold, also when they were away, and when a shop runs empty or full.
- **Admin shops** with endless stock, **taxes**, creation fees, shop limits, permissions and
  placeholders.
- **A record** of every purchase, sale and removed shop in the server log.
- **No trade is half done**: a trade stays in a journal until the disk holds it. After a killed server,
  money and items have both moved or are both back.

## Install

1. Put `soulmarket-<version>.soul` into the server's `plugins` folder.
2. Install an economy plugin.
3. Restart the server. `plugins/soulmarket/config.toml` appears with every setting explained.

Needs Soulshale 0.1.0-beta.39 (Minecraft 26.4.1) or later. The package holds the library for Linux
x86_64 (glibc 2.28 or later); build it yourself with `cargo build --release` for other platforms.

## Make a shop

Put a sign on a chest, trapped chest, barrel or shulker box, or next to it, and write:

| Line | What goes there | Example |
|---|---|---|
| 1 | leave empty: your name is added | |
| 2 | the amount one click trades | `16` |
| 3 | prices: `B` what a customer pays, `S` what a customer gets | `B 10 : S 5`, `B 10`, `S 5`, `B free` |
| 4 | the item's name, or `?` for the item in the chest | `iron ingot`, `?` |

With `?` on an empty chest, click the finished sign with the item in your hand. A shulker box cannot be
the chest of a shop that trades shulker boxes.

> [!NOTE]
> With [LockBlock](https://github.com/megapanelcloud/lockblock) installed, **sneak** while placing the sign. A click
> with a sign on a chest without sneaking makes a `[Private]` sign.

![An enchanted sword for sale: the item line carries a star](docs/images/sign-enchanted.png)

*Enchanted items are marked with a star.*

## For customers

| At a shop sign | What happens |
|---|---|
| Right-click | buy |
| Left-click | sell |
| Sneak and click | a whole stack |
| Right-click the chest | the view of the shop |

<img src="docs/images/menu.png" width="264" alt="The view of a shop: the item, a button to buy it, a closed button to sell it">

*The view of a shop that only sells.*

To remove a shop, its owner breaks the sign. Team members with `soulmarket.others` break other players'
signs while sneaking or in creative mode; otherwise their left-click sells like anybody's.

A shop keeps the place of its chest. When the chest is broken, its owner puts a new one in the same spot
and the shop opens again.

## Commands

| Command | Permission | What it does |
|---|---|---|
| `/market` | | Explains shops and lists the commands you may use |
| `/market info`, `/shopinfo`, `/sinfo` | `soulmarket.info` | The view of the shop you look at |
| `/market iteminfo`, `/iteminfo`, `/iinfo` | `soulmarket.iteminfo` | The item in your hand and what to write on a sign |
| `/market toggle` | `soulmarket.toggle` | Messages about your shops on or off |
| `/market reload` | `soulmarket.reload` | Reads `config.toml` again |

<img src="docs/images/iteminfo.png" width="640" alt="/iteminfo shows the name, the enchantments and what to write on the sign">

## Permissions

| Permission | Default | Allows |
|---|---|---|
| `soulmarket.create.buy` | everyone | shops that sell to customers |
| `soulmarket.create.sell` | everyone | shops that buy from customers |
| `soulmarket.buy` | everyone | buying at shops |
| `soulmarket.sell` | everyone | selling to shops |
| `soulmarket.info` | everyone | the view of a shop by command |
| `soulmarket.iteminfo` | everyone | `/iteminfo` |
| `soulmarket.toggle` | everyone | `/market toggle` |
| `soulmarket.adminshop` | operators | admin shops |
| `soulmarket.others` | operators | shops in other players' names, looking into and breaking theirs |
| `soulmarket.nofee` | operators | no creation fee |
| `soulmarket.notax` | operators | no tax on this player's own purchases and sales |
| `soulmarket.reload` | operators | `/market reload` |
| `soulmarket.limit.<name>` | nobody | the limit of the group `<name>` in the config |
| `soulmarket.limit.unlimited` | operators | any number of shops |

An **admin shop** has `Admin Shop` on line 1 (the name is in the config). Its stock and money never run
out, with or without a chest.

## Placeholders

With [soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders), or any plugin that
uses the server's placeholder service:

| Placeholder | Value | Example |
|---|---|---|
| `%soulmarket_shops%` | the player's shops | `4` |
| `%soulmarket_shop_limit%` | how many the player may have | `100`, `∞` |
| `%soulmarket_trades%` | trades at the player's shops | `35` |
| `%soulmarket_earned%` | money earned through shops | `287.51` |
| `%soulmarket_spent%` | money spent through own shops | `75.00` |
| `%soulmarket_notifications%` | shop messages | `on`, `off` |
| `%soulmarket_version%` | the plugin's version | `0.1.4` |

## Settings

Containers, limits, taxes, fees, what sneaking does, colors, sounds and more: see
[docs/CONFIGURATION.md](docs/CONFIGURATION.md). Texts are in `lang/` (English and German).

## Good to know

- Who may make a shop on a chest is decided by the protection plugins, such as LockBlock. A chest that
  nothing protects may get a shop from anyone, who then also owns its contents as far as SoulMarket is
  concerned.
- **Locked chests** (LockBlock): only the owner of the lock, the first name on the sign, can make a shop on
  a locked chest, not a member on a further line. That owner can always open the chest, and break it or the
  shop sign (sneak, or creative mode), even when the shop on it is somebody else's; the shop then ends
  without a fee refund. Break such a shop before you remove your lock: without the lock the chest counts as
  free, and it cannot be locked again while somebody else's shop is on it.
- **Every shop chest needs its own `[Private]` sign**, on the chest itself (on either half of a double
  chest). With LockBlock's `protect.connect-containers = true` one sign also locks the containers of the
  same kind next to it, but its owner counts as the owner of the lock only on the chest that carries the
  sign, and a connected chest takes no second `[Private]` sign. Leave a gap between shop chests.
- A lock whose first name is a group, such as `[Builders]`, belongs to all its members, but counts only
  while the member in question is online: a member's shop on such a chest trades only while they are on
  the server, and every other member can remove it.
- While a shop's owner is away, LockBlock answers by the UUID on the lock's sign, which it saves when the
  player uses the chest while online.
- **Use LockBlock 1.2.0 or later.** With an older version no shop can be made on a locked chest, shops on
  chests that are already locked trade only while their owner is online, and the owner of a lock can neither
  open nor break a chest under somebody else's shop.
- Trades are safe when the server is killed. SoulMarket notes each one before money moves and keeps the
  note until the saved player data is on disk. A trade that did not get there, also one a player saw happen
  a moment before the kill, is taken back as a whole at the next start. What an admin shop **pays** a player
  is left to the economy plugin: SoulBasics saves it together with the player. An economy plugin that writes
  such payments at once can, if the server is killed within a quarter of a second after the sale, leave the
  player with the money and the items.
- While the trade journal cannot be written (a full disk, or wrong file rights when the server starts),
  shops stay protected, but nothing is traded and no shop is made. Trading starts again by itself once it
  can be written.
- A data folder that turns read-only while the server runs: trading and new shops pause as soon as
  `accounts.json` cannot be written, and go on once it can. A shop made just before is missing from its
  owner's list if the server stops before that: removing it pays no fee back, and it does not count
  towards the limit.
- An item with very much data, such as a full book or a shulker box of books, cannot be traded: a sign
  cannot keep it. SoulMarket says so when the shop is made or the item is chosen.
- Money that is due, from a trade that did not happen, is taken off the journal before it is paid. A
  server killed within that instant does not pay it again; it is then missing.
- Two settings open a way to take from shops, so both are off: with `protection.hoppers-take = true`
  anybody can empty a shop with a hopper under its chest, and with `shops.allow-sell-above-buy = true`
  a shop that pays more than it asks can be drained of money.
- A creation fee is paid at once, but the sign is saved with the world. A server killed before the next
  save can bring the world back without the shop while the fee stays paid.
- SoulMarket does not convert shops of the Bukkit plugin: their signs are not shops until they are made
  again.

## Differences to ChestShop

Kept: the four lines of a shop sign, buying and selling by click, `?`, admin shops, stack trades,
partial trades, taxes, fees, limits, protection of sign and chest, `/iteminfo`, `/shopinfo`, offline
summaries.

Different or missing:

- Items are stored with their data on the sign; there are no item codes and no item database. Line 4 is a
  name or `?`.
- A sold-out shop says `(empty)` behind the amount; there is no stock counter.
- No `[restricted]` signs, no `/csgive`, `/csaccess` or `/csmetrics`.
- Empty shops stay; ChestShop can remove them by itself.
- No option to let only players with access to a sign's protection trade (`CHECK_ACCESS_FOR_SHOP_USE`). A
  protection plugin that refuses the click still stops the trade.
- No permissions per item; `blocked-items` in the config keeps items out of all shops.
- No hooks into LWC, WorldGuard, GriefPrevention and others. Protection plugins of Soulshale are asked
  through the server, LockBlock through its `lockblock:check` and `lockblock:owner` events.
- Money comes from Soulshale's economy service, not from Vault.

## License

[GPL-3.0](LICENSE). SoulMarket is a port of [ChestShop](https://github.com/ChestShop-authors/ChestShop-3)
(LGPL-2.1, Acrobot and contributors); see [NOTICE](NOTICE). The MegaPanel name and logo are not covered
by the GPL-3.0 license.

---
Made by [MegaPanel](https://megapanel.cloud/) · Host your Soulshale server now at [megapanel.cloud](https://megapanel.cloud/)

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
