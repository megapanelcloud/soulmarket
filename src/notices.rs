//! Telling owners what happens at their shops: now, a little later in one line, or when they
//! join again.

use std::sync::Arc;
use std::time::{Duration, Instant};

use soulshale_plugin::{BlockPos, Component, Owner, Player, Uuid, scheduler};

use crate::config::Settings;
use crate::economy;
use crate::logic::money::Cents;
use crate::logic::shop::Shop;
use crate::logic::stats::{Happened, Named, ShopEvent, Summary};
use crate::logic::trade::Side;
use crate::state::{State, lock};
use crate::texts::{self, Tone, line, sentence, value};

/// Trades of one customer with one item, not told yet.
#[derive(Clone, Debug)]
pub struct Batch {
    pub customer: String,
    /// The customer's side.
    pub side: Side,
    pub item: String,
    /// The translation key of an item without a name of its own.
    pub key: Option<String>,
    pub amount: u32,
    pub cents: Cents,
}

impl Batch {
    fn named(&self) -> Named<'_> {
        Named {
            name: &self.item,
            key: self.key.as_deref(),
        }
    }
}

/// An item in a message: translated by the reader's client where it has no name of its own.
fn item_name(settings: &Settings, name: &str, key: Option<&str>) -> Component {
    match key {
        Some(key) => Component::translatable(key).color(texts::color(settings, Tone::Value)),
        None => value(settings, name),
    }
}

fn online(player: Uuid) -> bool {
    Player::new(player).name().is_ok()
}

fn send_batch(settings: &Settings, owner: Uuid, batch: &Batch) {
    let key = match batch.side {
        Side::Buy => "notify.bought",
        Side::Sell => "notify.sold",
    };
    texts::tell(
        settings,
        owner,
        Tone::Plain,
        key,
        [
            value(settings, batch.customer.clone()),
            value(settings, batch.amount.to_string()),
            item_name(settings, &batch.item, batch.key.as_deref()),
            value(settings, economy::format(batch.cents)),
        ],
    );
}

/// A trade at an owner's shop.
pub fn trade(state: &Arc<State>, owner: Uuid, deal: Batch) {
    let settings = state.settings();
    if !settings.notifications.owner {
        return;
    }
    let id = economy::id(owner);
    if state.store.read(|a| a.get(&id).is_some_and(|a| a.quiet)) {
        return;
    }
    if !online(owner) {
        if settings.notifications.offline_summary {
            state.store.update(|accounts| {
                let account = accounts.entry(id).or_default();
                account.keep(deal.side, deal.named(), deal.amount, deal.cents);
            });
        }
        return;
    }
    let delay = settings.notifications.batch_seconds;
    if delay == 0 {
        send_batch(&settings, owner, &deal);
        return;
    }
    let first = {
        let mut batches = lock(&state.batches);
        let waiting = batches.entry(owner.to_u128()).or_default();
        let first = waiting.is_empty();
        match waiting.iter_mut().find(|b| {
            b.customer == deal.customer
                && b.side == deal.side
                && b.item == deal.item
                && b.key == deal.key
        }) {
            Some(same) => {
                same.amount = same.amount.saturating_add(deal.amount);
                same.cents = same.cents.saturating_add(deal.cents);
            }
            None => waiting.push(deal),
        }
        first
    };
    if first {
        let state = Arc::clone(state);
        let flushed = scheduler::run_on(Owner::Global, delay.saturating_mul(20), move |_| {
            flush(&state, owner);
            Ok(())
        });
        if let Err(e) = flushed {
            soulshale_plugin::warn!("a shop owner cannot be told of a trade: {e}");
        }
    }
}

fn flush(state: &State, owner: Uuid) {
    let waiting = lock(&state.batches)
        .remove(&owner.to_u128())
        .unwrap_or_default();
    let settings = state.settings();
    if online(owner) {
        for batch in &waiting {
            send_batch(&settings, owner, batch);
        }
    } else if settings.notifications.offline_summary {
        let id = economy::id(owner);
        state.store.update(|accounts| {
            let account = accounts.entry(id).or_default();
            for b in &waiting {
                account.keep(b.side, b.named(), b.amount, b.cents);
            }
        });
    }
}

fn event_key(what: Happened) -> &'static str {
    match what {
        Happened::Locked => "notify.locked",
        Happened::TakenBack => "notify.taken_back",
    }
}

fn place(settings: &Settings, (x, y, z): (i32, i32, i32)) -> [Component; 3] {
    [x, y, z].map(|n| value(settings, n.to_string()))
}

/// Something the owner should act on: told now, or when they join again.
fn shop_event(state: &State, owner: Uuid, event: ShopEvent) {
    let settings = state.settings();
    if online(owner) {
        let key = event_key(event.what);
        let about = format!("{key} {:?}", event.at);
        warn(state, owner, &about, key, place(&settings, event.at));
        return;
    }
    let id = economy::id(owner);
    let wanted = settings.notifications.owner && settings.notifications.offline_summary;
    let known = state.store.read(|a| {
        a.get(&id)
            .is_some_and(|a| a.quiet || a.events.contains(&event))
    });
    if wanted && !known {
        state
            .store
            .update(|accounts| accounts.entry(id).or_default().keep_event(event));
    }
}

/// The shop's chest counts as locked against its owner.
pub fn locked_out(state: &State, owner: Uuid, pos: BlockPos) {
    let event = ShopEvent {
        what: Happened::Locked,
        at: (pos.x, pos.y, pos.z),
    };
    shop_event(state, owner, event);
}

/// The owner of the chest's lock ended somebody's shop on it.
pub fn taken_back(state: &State, shop: &Shop, pos: BlockPos) {
    if let Some(owner) = shop.owner_id().and_then(economy::uuid) {
        let event = ShopEvent {
            what: Happened::TakenBack,
            at: (pos.x, pos.y, pos.z),
        };
        shop_event(state, owner, event);
    }
}

/// A shop lacks something. Told to an owner who is here, not again for a while.
pub fn warn(
    state: &State,
    owner: Uuid,
    about: &str,
    key: &str,
    args: impl IntoIterator<Item = Component>,
) {
    let settings = state.settings();
    let id = economy::id(owner);
    if !settings.notifications.owner
        || !online(owner)
        || state.store.read(|a| a.get(&id).is_some_and(|a| a.quiet))
    {
        return;
    }
    let wait = Duration::from_secs(settings.notifications.stock_warning_seconds);
    let now = Instant::now();
    let about = format!("{id} {about}");
    {
        let mut warned = lock(&state.warned);
        if warned
            .get(&about)
            .is_some_and(|&at| now.duration_since(at) < wait)
        {
            return;
        }
        warned.insert(about, now);
    }
    texts::tell(&settings, owner, Tone::Accent, key, args);
}

/// What happened while the owner was away, told once.
pub fn welcome_back(state: &Arc<State>, player: Uuid) {
    if !online(player) {
        return;
    }
    let id = economy::id(player);
    let empty = state.store.read(|a| {
        a.get(&id)
            .is_none_or(|a| a.away.is_empty() && a.events.is_empty())
    });
    if empty {
        return;
    }
    let (away, more, events) = state.store.update(|accounts| {
        let account = accounts.entry(id).or_default();
        let more = std::mem::take(&mut account.more_away);
        let events = std::mem::take(&mut account.events);
        (std::mem::take(&mut account.away), more, events)
    });
    let settings = state.settings();
    if !away.is_empty() {
        report(&settings, player, &away, more);
    }
    for event in events {
        let at = place(&settings, event.at);
        texts::tell(&settings, player, Tone::Accent, event_key(event.what), at);
    }
}

fn report(settings: &Settings, player: Uuid, away: &[Summary], more: u32) {
    let total = |sold: bool| {
        away.iter()
            .filter(|s| s.sold == sold)
            .fold(0i64, |sum, s| sum.saturating_add(s.cents))
    };
    texts::tell(settings, player, Tone::Accent, "away.title", []);
    for s in away {
        let key = if s.sold { "away.sold" } else { "away.bought" };
        let body = sentence(
            settings,
            Tone::Plain,
            key,
            [
                value(settings, s.amount.to_string()),
                item_name(settings, &s.item, s.key.as_deref()),
                value(settings, economy::format(s.cents)),
            ],
        );
        let text = Component::text("  • ")
            .color(texts::color(settings, Tone::Accent))
            .append(body);
        texts::send(player, text.into());
    }
    if more > 0 {
        let count = value(settings, more.to_string());
        texts::tell(settings, player, Tone::Plain, "away.more", [count]);
    }
    let body = sentence(
        settings,
        Tone::Good,
        "away.total",
        [
            value(settings, economy::format(total(true))),
            value(settings, economy::format(total(false))),
        ],
    );
    texts::send(player, line(settings, body).into());
}
