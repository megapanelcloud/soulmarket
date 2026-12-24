//! What players write on signs.

use std::sync::Arc;

use soulshale_plugin::event::SignChangeEvent;
use soulshale_plugin::{Ctx, Event as _, Owner, Result, scheduler};

use crate::logic::sign::{self, Problem};
use crate::state::State;
use crate::texts::{Tone, tell, value};

pub fn on_sign_change(
    state: &Arc<State>,
    ctx: &Ctx<'_>,
    e: &mut SignChangeEvent<'_>,
) -> Result<()> {
    let view = state.view(ctx, e.world());
    let (world, pos, player) = (e.world(), e.pos(), e.player());
    if view.shop_at(pos).is_some() {
        e.cancel();
        return Ok(());
    }
    if !e.front() {
        return Ok(());
    }
    let settings = state.settings();
    match sign::read(&e.lines(), settings.shops.max_quantity) {
        None => Ok(()),
        Some(Err(problem)) => {
            let key = match problem {
                Problem::Quantity => "create.bad_quantity",
                Problem::Price => "create.bad_price",
                Problem::Item => "create.no_item_line",
            };
            let max = value(&settings, settings.shops.max_quantity.to_string());
            tell(&settings, player, Tone::Bad, key, [max]);
            Ok(())
        }
        Some(Ok(request)) => {
            // Once the sign carries its text.
            let state = Arc::clone(state);
            scheduler::run_on(Owner::of_block(world, pos), 1, move |ctx| {
                super::create::create(&state, ctx, world, pos, player, &request)
            })?;
            Ok(())
        }
    }
}
