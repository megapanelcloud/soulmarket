<img src="docs/images/icon.png" width="96" alt="">

# SoulMarket

Player shops made of a chest and a sign on [Soulshale](https://github.com/hthoene/soulshale) servers.
Players buy and sell items with each other by clicking the sign. SoulMarket is a native port of the
Bukkit plugin [ChestShop](https://github.com/ChestShop-authors/ChestShop-3) by Acrobot and
contributors, and keeps its way of writing signs.

![A shop sign on a chest; the chat shows a purchase and a sale](docs/images/shop.png)

*Steve buys diamonds from Alice and sells them back. Screenshots are of a SoulMarket test server, taken
in the free [Minecraft web client](https://github.com/zardoy/minecraft-web-client), not in Mojang's
game.*

> [!TIP]
> **Need a Minecraft server?** Host your Soulshale server at [MegaPanel](https://megapanel.cloud/): free Soulshale package, plugins, console and backups in one panel.

> [!IMPORTANT]
> Shops with prices need an **economy plugin**, for example
> [SoulBasics](https://github.com/megapanelcloud/soulbasics). Without one, SoulMarket says so and only free shops work.

- **Four lines make a shop.** Name, amount, prices, item. `?` takes the item from the chest, with its
  name and enchantments.
- **Buy and sell** by clicking; sneak to trade a whole stack. Partial trades when stock, money or room
  do not reach.
- **Exactly the item** that was offered: enchanted, renamed and filled items never pass for plain ones.
- **Protected**: sign and chest against breaking, explosions, pistons, fire, mobs, hoppers and hopper
  minecarts; nobody else opens the chest or joins a second chest to it.
- **A view of each shop** with price, stock and buttons, for customers who open the chest or type
  `/shopinfo`.
- **Owners hear** what sold, also when they were away, and when a shop runs empty or full.
- **Admin shops** with endless stock, **taxes**, creation fees, shop limits, permissions and
  placeholders.
- **No trade is half done**: a journal gives money back when the server is killed before the items are
  saved.

## Install

1. Put `soulmarket-<version>.soul` into the server's `plugins` folder.
2. Install an economy plugin.
3. Restart the server. `plugins/soulmarket/config.toml` appears with every setting explained.

Needs Soulshale 0.1.0-beta.38 (Minecraft 26.4.1) or later. The package holds the library for Linux
x86_64; build it yourself with `cargo build --release` for other platforms.

## Make a shop

Put a sign on a chest, trapped chest, barrel or shulker box, or next to it, and write:

| Line | What goes there | Example |
|---|---|---|
| 1 | leave empty: your name is added | |
| 2 | the amount one click trades | `16` |
| 3 | prices: `B` what a customer pays, `S` what a customer gets | `B 10 : S 5`, `B 10`, `S 5`, `B free` |
| 4 | the item's name, or `?` for the item in the chest | `iron ingot`, `?` |

With `?` on an empty chest, click the finished sign with the item in your hand.

> [!NOTE]
> With [LockBlock](https://github.com/megapanelcloud/lockblock) installed, **sneak** while placing the sign. A click
> with a sign on a chest without sneaking makes a `[Private]` sign.

![An enchanted sword for sale: the item line carries a star](docs/images/sign-enchanted.png)

*Enchanted items are marked with a star (web client, as above).*

## For customers

| At a shop sign | What happens |
|---|---|
| Right-click | buy |
| Left-click | sell |
| Sneak and click | a whole stack |
| Right-click the chest | the view of the shop |

<img src="docs/images/menu.png" width="264" alt="The view of a shop: the item, a button to buy it, a closed button to sell it">

*The view of a shop that only sells.*

To remove a shop, its owner breaks the sign.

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
| `soulmarket.notax` | operators | no tax |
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
| `%soulmarket_version%` | the plugin's version | `0.1.0` |

## Settings

Containers, limits, taxes, fees, what sneaking does, colors, sounds and more: see
[docs/CONFIGURATION.md](docs/CONFIGURATION.md). Texts are in `lang/` (English and German).

## Good to know

- Who may make a shop on a chest is decided by the protection plugins, such as LockBlock. A chest that
  nothing protects may get a shop from anyone, who then also owns its contents as far as SoulMarket is
  concerned.
- Trades are safe when the server is killed. SoulMarket notes each one before money moves and gives the
  money back at the next start if the items were not saved. What an admin shop **pays** a player is left
  to the economy plugin: SoulBasics saves it together with the player. An economy plugin that writes such
  payments at once can, if the server is killed within a quarter of a second after the sale, leave the
  player with the money and the items.
- Two settings open a way to take from shops, so both are off: with `protection.hoppers-take = true`
  anybody can empty a shop with a hopper under its chest, and with `shops.allow-sell-above-buy = true`
  a shop that pays more than it asks can be drained of money.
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
- No permissions per item; `blocked-items` in the config keeps items out of all shops.
- No hooks into LWC, WorldGuard, GriefPrevention and others. Protection plugins of Soulshale are asked
  through the server, LockBlock through its `lockblock:check` event.
- Money comes from Soulshale's economy service, not from Vault.

## License

[GPL-3.0](LICENSE). SoulMarket is a port of [ChestShop](https://github.com/ChestShop-authors/ChestShop-3)
(LGPL-2.1, Acrobot and contributors); see [NOTICE](NOTICE). The MegaPanel name and logo are not covered
by the GPL-3.0 license.

---
Made by [MegaPanel](https://megapanel.cloud/) · Host your Soulshale server now at [megapanel.cloud](https://megapanel.cloud/)

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
