//! What a new shop has to pass.

use soulshale_plugin::{BlockPos, OfflinePlayer, Player, Uuid};

use super::{Check, Refusal};
use crate::config::Settings;
use crate::economy::{self, Failure};
use crate::logic::chest::Offset;
use crate::logic::journal::Move;
use crate::logic::money::{self, Cents};
use crate::logic::shop::Owner;
use crate::logic::sign::{Request, same_name};
use crate::logic::stats::{self, parse_place};
use crate::permissions as node;
use crate::state::{State, find_world};
use crate::trade::tax_account;
use crate::world::{View, add};

fn player_owner(uuid: Uuid, name: String) -> Owner {
    Owner::Player {
        id: economy::id(uuid),
        name,
    }
}

/// The owner the first line names. Who may not name others gets the shop themselves.
pub fn owner(settings: &Settings, player: Uuid, line: &str) -> Check<Owner> {
    let name = Player::new(player).name()?;
    let own = line.is_empty() || same_name(line, &name);
    if !own && line.eq_ignore_ascii_case(&settings.shops.admin_name) {
        return Ok(if node::has(player, node::ADMINSHOP) {
            Ok(Owner::Admin)
        } else {
            Err(Refusal::new("error.permission"))
        });
    }
    if own || !node::has(player, node::OTHERS) {
        return Ok(Ok(player_owner(player, name)));
    }
    Ok(match OfflinePlayer::find(line) {
        Ok((other, name)) => Ok(player_owner(other.uuid, name)),
        Err(_) => Err(Refusal::with("create.unknown_player", line)),
    })
}

pub fn permissions_and_prices(settings: &Settings, player: Uuid, request: &Request) -> Check<()> {
    let prices = request.prices;
    let lacks = |price: Option<Cents>, node: &str| price.is_some() && !node::has(player, node);
    if lacks(prices.buy, node::CREATE_BUY) || lacks(prices.sell, node::CREATE_SELL) {
        return Ok(Err(Refusal::new("error.permission")));
    }
    if !settings.shops.allow_sell_above_buy
        && matches!((prices.buy, prices.sell), (Some(buy), Some(sell)) if sell > buy)
    {
        return Ok(Err(Refusal::new("create.sell_above_buy")));
    }
    let paid = [prices.buy, prices.sell].into_iter().flatten();
    if paid.clone().any(|p| p > 0) {
        if !economy::available() {
            return Ok(Err(Refusal::new("error.no_economy")));
        }
        let step = economy::step();
        if paid.clone().any(|p| p % step != 0) {
            let step = economy::format(step);
            return Ok(Err(Refusal::with("create.price_step", step)));
        }
    }
    Ok(Ok(()))
}

/// Whether the player may use this container, and nobody else has a shop on it.
pub fn access(
    state: &State,
    view: &View<'_>,
    sign: BlockPos,
    offset: Offset,
    player: Uuid,
    owner: &Owner,
) -> Check<()> {
    let container = add(sign, offset);
    for half in view.halves(container) {
        if !crate::access::may_open(state, view, player, half)? {
            return Ok(Err(Refusal::new("create.protected")));
        }
    }
    // Somebody who may only use a locked chest makes no shop on it.
    if let Some(id) = owner.id()
        && crate::access::locked(state, view, container)?
        && !crate::access::owns_lock(state, view, id, container)?
    {
        return Ok(Err(Refusal::new("create.locked_by_other")));
    }
    let taken = view
        .shops_touching(container)
        .iter()
        .any(|f| f.shop.owner.id() != owner.id());
    Ok(if taken {
        Err(Refusal::new("create.taken"))
    } else {
        Ok(())
    })
}

/// How many shops this player may have; `None`: any number.
pub fn shop_limit(settings: &Settings, player: Uuid) -> Option<u32> {
    if node::has(player, node::UNLIMITED) {
        return None;
    }
    let groups = settings
        .shops
        .limits
        .iter()
        .filter(|(group, _)| node::has(player, &node::limit_node(group)))
        .map(|(_, &limit)| limit);
    stats::limit(settings.shops.max_per_player, groups)
}

pub fn limit(state: &State, view: &View<'_>, player: Uuid, owner: &Owner) -> Check<()> {
    let settings = state.settings();
    let own = owner.id() == Some(economy::id(player).as_str());
    let Some(max) = shop_limit(&settings, player).filter(|_| own) else {
        return Ok(Ok(()));
    };
    let id = economy::id(player);
    let places = state
        .store
        .read(|a| a.get(&id).map(|a| a.shops.clone()))
        .unwrap_or_default();
    if places.len() < max as usize {
        return Ok(Ok(()));
    }
    // Shops that went without the plugin noticing do not count.
    let stale: Vec<&String> = places.iter().filter(|p| gone(view, p)).collect();
    if places.len() - stale.len() < max as usize {
        state.store.update(|accounts| {
            if let Some(account) = accounts.get_mut(&id) {
                account.shops.retain(|p| !stale.contains(&p));
            }
        });
        return Ok(Ok(()));
    }
    Ok(Err(Refusal::with("create.limit", max.to_string())))
}

/// Whether a remembered shop certainly has no sign any more. An unloaded chunk tells nothing.
fn gone(view: &View<'_>, place: &str) -> bool {
    let Some((world, x, y, z)) = parse_place(place) else {
        return true;
    };
    let Some(world) = find_world(world) else {
        return false;
    };
    match view.ctx.world(world).block(BlockPos { x, y, z }) {
        Ok(state) if state.0 != soulshale_plugin::abi::block_state::NONE => {
            view.blocks.of(state).sign.is_none()
        }
        _ => false,
    }
}

/// The creation fee, taken now, and the account it went to. The error is what it costs.
pub fn take_fee(
    settings: &Settings,
    player: Uuid,
    owner: &Owner,
) -> Result<(Cents, Option<String>), (Cents, Failure)> {
    let fee = money::from_f64(money::to_f64(settings.creation_fee()));
    if fee <= 0 || *owner == Owner::Admin || node::has(player, node::NOFEE) {
        return Ok((0, None));
    }
    let movement = Move {
        from: Some(economy::id(player)),
        to: tax_account(settings),
        cents: fee,
    };
    match economy::apply(&movement) {
        Ok(()) => Ok((fee, movement.to)),
        Err(why) => Err((fee, why)),
    }
}
