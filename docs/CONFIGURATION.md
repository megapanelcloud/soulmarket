# Configuration

`plugins/soulmarket/config.toml` is written at the first start. `/market reload` reads it again; when the
file cannot be read, the old settings stay and the command says why. New permission groups under
`[shops.limits]` need a restart.

## General

| Setting | Default | Meaning |
|---|---|---|
| `language` | `en_us` | Language of signs and the console. Chat and menus follow each player's client. Shipped: `en_us`, `de_de`. |

## `[shops]`

| Setting | Default | Meaning |
|---|---|---|
| `containers` | chest, trapped chest, barrel, shulker box | What a shop sells from. `shulker_box` stands for every color. |
| `max-quantity` | `3456` | The most items one click may trade. |
| `max-per-player` | `100` | Shops per player; `0` is no limit. |
| `admin-name` | `Admin Shop` | Line 1 of an admin shop. |
| `creation-fee` | `0.0` | Money taken for a new shop. |
| `removal-refund` | `0.0` | Given back once when the owner breaks the shop; never more than the fee. It comes from the account that got the fee (see `[tax]`). |
| `allow-sell-above-buy` | `false` | Allow shops that pay more for an item than they ask for it. |
| `display-item` | `true` | A small floating copy of the item above the chest, when there is air. |
| `blocked-items` | `[]` | Items no shop may trade, e.g. `["minecraft:bedrock"]`. |

`[shops.limits]` raises the limit for groups: `vip = 250` makes the permission `soulmarket.limit.vip`. A
player with several gets the highest.

## `[trade]`

| Setting | Default | Meaning |
|---|---|---|
| `sneak` | `stack` | A click while sneaking trades a `stack`, `everything`, or nothing special (`off`). |
| `partial` | `true` | Trade as much as money, stock and room allow when the full amount does not. |
| `reverse-buttons` | `false` | Left-click buys, right-click sells. |
| `ignore-creative` | `true` | No trading in creative mode. |
| `cooldown` | `250` | Milliseconds between two trades of a player. |

A price is for the amount on the sign. For a different amount the buyer pays the share rounded up and the
seller gets it rounded down, in the smallest unit of the economy.

## `[tax]`

| Setting | Default | Meaning |
|---|---|---|
| `percent` | `0.0` | Part of the money a player shop trade moves, kept from the receiver. |
| `admin-percent` | `0.0` | The same at admin shops. |
| `account` | empty | The player who receives taxes and fees; empty: the money is gone. A name no player of the server has is reported at the start and by `/market reload`. |

A refund of a creation fee is taken from the account that got the fee. While that account cannot pay it,
or the owner's account cannot take it, the refund waits and is tried again whenever a player joins. A
fee that went to nobody is paid back with new money.

## `[protection]`, `[notifications]`, `[feedback]`, `[logging]`

| Setting | Default | Meaning |
|---|---|---|
| `protection.hoppers-take` | `false` | Hoppers and hopper minecarts may take items out of shop chests. Putting in always works. **With `true` anybody can empty a shop with a hopper under its chest.** |
| `notifications.owner` | `true` | Tell owners what customers do. |
| `notifications.batch-seconds` | `3` | Trades within this time are told in one line. |
| `notifications.offline-summary` | `true` | Tell owners at their next join what happened meanwhile. |
| `notifications.stock-warning-seconds` | `600` | How often an owner hears that the same shop is empty or full. |
| `feedback.sounds` | `true` | Sounds for a trade and a refusal. |
| `logging.trades` | `true` | A line in the server log for every purchase, sale and removed shop, with names, item, price and place. |

## `[colors]`

Chat and menus take `accent`, `text`, `value`, `good` and `bad` as color names or `#rrggbb`. The sign lines
`sign-owner`, `sign-amount`, `sign-buy`, `sign-sell` and `sign-item` take color names such as `dark_green`
or `#rrggbb`. `sign-glow` (`true`) puts a light edge around the letters, as a glow ink sac does, so dark
colors stay readable on dark wood. A sign takes new colors with its next trade.

## Data

`plugins/soulmarket/accounts.json` holds each owner's shop places and statistics. A file that cannot be
read is renamed to `accounts.json.broken-<time>` and the plugin starts with an empty one; counts,
earnings and fee refunds of existing shops then start from nothing. `trades.log` is the journal of trades
that are not saved yet and of refunds still to be paid; do not delete it. While it cannot be written,
nothing is traded and no shop is made; the server log says so once. A shop itself is kept on its
sign.
