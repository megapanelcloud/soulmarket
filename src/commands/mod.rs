//! `/market`, `/iteminfo` and `/shopinfo`.

mod iteminfo;
mod shopinfo;

use soulshale_plugin::{
    ClickEvent, Command, Component, Concurrent, Invocation, Load, Result, Sender, Uuid,
};

use crate::SoulMarket;
use crate::config::{Settings, Sneak};
use crate::economy;
use crate::permissions as node;
use crate::state::State;
use crate::texts::{self, Tone, line, sentence};
use crate::trade;

type Tree = Command<SoulMarket, Concurrent>;

pub fn register(load: &mut Load<SoulMarket, Concurrent>) -> Result<()> {
    load.command(market())?;
    for name in ["iteminfo", "iinfo"] {
        load.command(iteminfo_command(name))?;
    }
    for name in ["shopinfo", "sinfo"] {
        load.command(shopinfo_command(name))?;
    }
    Ok(())
}

fn iteminfo_command(name: &str) -> Tree {
    Command::literal(name)
        .requires(node::ITEMINFO)
        .executes(|p: &SoulMarket, ctx, inv| iteminfo::run(&p.0, ctx, inv))
}

fn shopinfo_command(name: &str) -> Tree {
    Command::literal(name)
        .requires(node::INFO)
        .executes(|p: &SoulMarket, ctx, inv| shopinfo::run(&p.0, ctx, inv))
}

fn market() -> Tree {
    Command::literal("market")
        .executes(|p: &SoulMarket, _, inv| help(&p.0, inv))
        .then(Command::literal("help").executes(|p: &SoulMarket, _, inv| help(&p.0, inv)))
        .then(shopinfo_command("info"))
        .then(iteminfo_command("iteminfo"))
        .then(
            Command::literal("toggle")
                .requires(node::TOGGLE)
                .executes(|p: &SoulMarket, _, inv| toggle(&p.0, inv)),
        )
        .then(
            Command::literal("reload")
                .requires(node::RELOAD)
                .executes(|p: &SoulMarket, _, inv| reload(&p.0, inv)),
        )
}

/// The player who runs the command; the console is told that it cannot.
pub fn player(state: &State, inv: &Invocation<'_>) -> Result<Option<Uuid>> {
    if let Sender::Player(uuid) = inv.sender() {
        return Ok(Some(uuid));
    }
    let text = texts::local(&state.settings(), "error.players_only", &[]);
    inv.reply(&Component::text(text).into())?;
    Ok(None)
}

/// Answers a player in their language and the console in the config's.
fn reply(
    settings: &Settings,
    inv: &Invocation<'_>,
    tone: Tone,
    key: &str,
    args: &[&str],
) -> Result<()> {
    let text = match inv.sender() {
        Sender::Player(_) => {
            let values = args.iter().map(|a| texts::value(settings, *a));
            line(
                settings,
                sentence(settings, tone, key, values.collect::<Vec<_>>()),
            )
        }
        _ => Component::text(texts::local(settings, key, args)),
    };
    inv.reply(&text.into())
}

/// One line of the help: the command, clickable, and what it does.
fn entry(settings: &Settings, command: &str, key: &str) -> Component {
    Component::text(command)
        .color(texts::color(settings, Tone::Accent))
        .click(ClickEvent::SuggestCommand(command.to_owned()))
        .append(Component::text("  ").append(sentence(settings, Tone::Plain, key, [])))
}

fn help(state: &State, inv: &Invocation<'_>) -> Result<i32> {
    let settings = state.settings();
    let Sender::Player(player) = inv.sender() else {
        let text = format!("SoulMarket {}: /market reload", env!("CARGO_PKG_VERSION"));
        inv.reply(&Component::text(text).into())?;
        return Ok(1);
    };
    let title = sentence(&settings, Tone::Accent, "help.title", []);
    inv.reply(&line(&settings, title).into())?;
    if node::has(player, node::CREATE_BUY) || node::has(player, node::CREATE_SELL) {
        for key in [
            "help.create",
            "help.line1",
            "help.line2",
            "help.line3",
            "help.line4",
        ] {
            inv.reply(&sentence(&settings, Tone::Plain, key, []).into())?;
        }
    }
    let clicks = if settings.trade.reverse_buttons {
        "help.use_reversed"
    } else {
        "help.use"
    };
    inv.reply(&sentence(&settings, Tone::Plain, clicks, []).into())?;
    let sneak = match settings.trade.sneak {
        Sneak::Stack => Some("help.sneak_stack"),
        Sneak::Everything => Some("help.sneak_everything"),
        Sneak::Off => None,
    };
    if let Some(sneak) = sneak {
        inv.reply(&sentence(&settings, Tone::Plain, sneak, []).into())?;
    }
    for (command, key, permission) in [
        ("/market info", "help.info", node::INFO),
        ("/market iteminfo", "help.iteminfo", node::ITEMINFO),
        ("/market toggle", "help.toggle", node::TOGGLE),
        ("/market reload", "help.reload", node::RELOAD),
    ] {
        if node::has(player, permission) {
            inv.reply(&entry(&settings, command, key).into())?;
        }
    }
    Ok(1)
}

fn toggle(state: &State, inv: &Invocation<'_>) -> Result<i32> {
    let Some(player) = player(state, inv)? else {
        return Ok(0);
    };
    let id = economy::id(player);
    let quiet = state.store.update(|accounts| {
        let account = accounts.entry(id).or_default();
        account.quiet = !account.quiet;
        account.quiet
    });
    let key = if quiet { "toggle.off" } else { "toggle.on" };
    reply(&state.settings(), inv, Tone::Good, key, &[])?;
    Ok(1)
}

fn reload(state: &State, inv: &Invocation<'_>) -> Result<i32> {
    match crate::read_settings() {
        Ok(settings) => {
            texts::use_language(&settings);
            state.replace_settings(settings);
            let settings = state.settings();
            reply(&settings, inv, Tone::Good, "reload.done", &[])?;
            trade::warn_unknown_tax_account(&settings);
            if let Some(name) = trade::unknown_tax_account(&settings) {
                reply(&settings, inv, Tone::Bad, "reload.tax_account", &[name])?;
            }
            Ok(1)
        }
        Err(why) => {
            reply(&state.settings(), inv, Tone::Bad, "reload.failed", &[&why])?;
            Ok(0)
        }
    }
}
