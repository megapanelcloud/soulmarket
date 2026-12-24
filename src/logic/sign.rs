//! The four lines of a shop sign as ChestShop writes them: owner, amount, prices, item.

use super::money::{self, Cents};

/// The longest line the plugin writes.
pub const LINE_WIDTH: usize = 15;

/// The item line that means "take the item from the chest or from my hand".
pub const AUTOFILL: &str = "?";

/// What a player wrote on a sign that asks for a shop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// A price line with `B` or `S`, not only numbers.
    pub marked: bool,
    /// The first line; empty: the writer.
    pub owner: String,
    /// What one click trades.
    pub quantity: u32,
    pub prices: Prices,
    pub item: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Prices {
    /// What a player pays for the amount.
    pub buy: Option<Cents>,
    /// What a player gets for it.
    pub sell: Option<Cents>,
}

/// How a price line was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PriceLine {
    pub prices: Prices,
    /// A `B` or `S` stands on it, so it is meant as a price.
    pub marked: bool,
}

/// Why the lines of a sign that looks like a shop make none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Quantity,
    Price,
    Item,
}

/// What a sign's lines ask for. `None` for an ordinary sign; a sign with a `B` or `S` price is
/// meant as a shop, so what else is wrong on it is named.
pub fn read(lines: &[&str], max_quantity: u32) -> Option<Result<Request, Problem>> {
    let [owner, quantity, price, item] = lines else {
        return None;
    };
    let (owner, quantity, price, item) = (clean(owner), clean(quantity), clean(price), clean(item));
    let Some(prices) = price_line(&price) else {
        let meant = marked(&price) && quantity_of(&quantity, max_quantity).is_some();
        return meant.then_some(Err(Problem::Price));
    };
    let count = quantity_of(&quantity, max_quantity);
    let complete = count.is_some() && !item.is_empty();
    // Numbers alone are a shop only when all of it fits; else it is somebody's list.
    if !prices.marked && !complete {
        return None;
    }
    let Some(quantity) = count else {
        return Some(Err(Problem::Quantity));
    };
    if item.is_empty() {
        return Some(Err(Problem::Item));
    }
    Some(Ok(Request {
        marked: prices.marked,
        owner,
        quantity,
        prices: prices.prices,
        item,
    }))
}

/// A line without color codes and outer spaces.
pub fn clean(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '§' => drop(chars.next()),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim().to_owned()
}

/// The amount of the second line, also in ChestShop's counter form `Q 64 : C 12`.
pub fn quantity_of(line: &str, max: u32) -> Option<u32> {
    let line = match line.strip_prefix("Q ").and_then(|l| l.split_once(':')) {
        Some((quantity, _)) => quantity.trim(),
        None => line,
    };
    if line.is_empty() || !line.bytes().all(|b| b.is_ascii_digit()) || line.starts_with('0') {
        return None;
    }
    line.parse().ok().filter(|n| (1..=max).contains(n))
}

fn marked(line: &str) -> bool {
    line.split(':').any(|part| {
        let part = part.trim().to_ascii_lowercase();
        let number = part
            .trim_start_matches(['b', 's'])
            .trim_end_matches(['b', 's'])
            .trim();
        number != part && number.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == '-')
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Buy,
    Sell,
}

/// `B 10`, `10 B`, `B 10 : S 5`, or bare numbers: the first one buys, the second sells.
pub fn price_line(line: &str) -> Option<PriceLine> {
    let parts: Vec<&str> = line.split(':').map(str::trim).collect();
    if parts.len() > 2 {
        return None;
    }
    let mut prices = Prices::default();
    let mut any_marker = false;
    for (at, part) in parts.iter().enumerate() {
        let lower = part.to_ascii_lowercase();
        let (side, number) = if let Some(rest) = lower.strip_prefix('b') {
            (Some(Side::Buy), rest)
        } else if let Some(rest) = lower.strip_prefix('s') {
            (Some(Side::Sell), rest)
        } else if let Some(rest) = lower.strip_suffix('b') {
            (Some(Side::Buy), rest)
        } else if let Some(rest) = lower.strip_suffix('s') {
            (Some(Side::Sell), rest)
        } else {
            (None, lower.as_str())
        };
        any_marker |= side.is_some();
        let price = money::parse(number.trim())?;
        let side = side.unwrap_or(if at == 0 { Side::Buy } else { Side::Sell });
        let slot = match side {
            Side::Buy => &mut prices.buy,
            Side::Sell => &mut prices.sell,
        };
        if slot.replace(price).is_some() {
            return None;
        }
    }
    Some(PriceLine {
        prices,
        marked: any_marker,
    })
}

/// The price line the plugin writes: `B 10 : S 5`, closer together when it is too long.
pub fn price_text(prices: Prices) -> String {
    let (buy, sell) = price_parts(prices, " ");
    let line = join(&buy, &sell, " : ");
    if line.chars().count() <= LINE_WIDTH {
        return line;
    }
    let (buy, sell) = price_parts(prices, "");
    join(&buy, &sell, ":")
}

/// The two halves of a price line, empty for a side the shop does not offer.
pub fn price_parts(prices: Prices, space: &str) -> (String, String) {
    let part = |letter: char, price: Option<Cents>| {
        price.map_or(String::new(), |p| {
            format!("{letter}{space}{}", money::plain(p))
        })
    };
    (part('B', prices.buy), part('S', prices.sell))
}

fn join(buy: &str, sell: &str, between: &str) -> String {
    match (buy.is_empty(), sell.is_empty()) {
        (false, false) => format!("{buy}{between}{sell}"),
        _ => format!("{buy}{sell}"),
    }
}

/// Whether two owner lines name the same, ignoring case and spaces (`Admin Shop`, `adminshop`).
pub fn same_name(a: &str, b: &str) -> bool {
    let letters = |s: &str| {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    letters(a) == letters(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prices(buy: Option<Cents>, sell: Option<Cents>) -> Prices {
        Prices { buy, sell }
    }

    #[test]
    fn price_lines_take_every_form_of_the_original() {
        for (line, buy, sell) in [
            ("B 10", Some(1000), None),
            ("10 B", Some(1000), None),
            ("S5.5", None, Some(550)),
            ("B 10 : S 5", Some(1000), Some(500)),
            ("b10:s5", Some(1000), Some(500)),
            ("5 S : 10 B", Some(1000), Some(500)),
            ("10 : 5", Some(1000), Some(500)),
            ("B free", Some(0), None),
            ("10", Some(1000), None),
        ] {
            assert_eq!(
                price_line(line).map(|p| p.prices),
                Some(prices(buy, sell)),
                "{line}"
            );
        }
        for line in [
            "",
            "B",
            "B -1",
            "B 1e9",
            "B NaN",
            "B 1 : B 2",
            "1:2:3",
            "B 1 S 2",
            "BB 1",
            "B 1,5",
        ] {
            assert_eq!(price_line(line), None, "{line}");
        }
    }

    #[test]
    fn a_full_sign_is_a_request() {
        let got = read(&["", "64", "B 10 : S 5", "Iron Ingot"], 3456);
        assert_eq!(
            got,
            Some(Ok(Request {
                marked: true,
                owner: String::new(),
                quantity: 64,
                prices: prices(Some(1000), Some(500)),
                item: "Iron Ingot".to_owned(),
            }))
        );
    }

    #[test]
    fn ordinary_signs_stay_ordinary() {
        for lines in [
            ["", "", "", ""],
            ["Welcome", "to my", "house", ""],
            ["", "1", "2", ""],
            ["Rules", "1", "be nice", "2"],
            ["[Private]", "Steve", "", ""],
        ] {
            assert_eq!(read(&lines, 3456), None, "{lines:?}");
        }
    }

    #[test]
    fn a_sign_meant_as_a_shop_names_its_problem() {
        let problem = |lines: [&str; 4]| read(&lines, 3456).and_then(Result::err);
        assert_eq!(problem(["", "0", "B 1", "Stone"]), Some(Problem::Quantity));
        assert_eq!(
            problem(["", "9999", "B 1", "Stone"]),
            Some(Problem::Quantity)
        );
        assert_eq!(problem(["", "-1", "B 1", "Stone"]), Some(Problem::Quantity));
        assert_eq!(problem(["", "1", "B -1", "Stone"]), Some(Problem::Price));
        assert_eq!(problem(["", "1", "B 1.999", "Stone"]), Some(Problem::Price));
        assert_eq!(problem(["", "1", "B 1", ""]), Some(Problem::Item));
    }

    #[test]
    fn color_codes_do_not_count() {
        assert_eq!(clean("§a B 1 §r"), "B 1");
        assert_eq!(quantity_of("Q 64 : C 12", 3456), Some(64));
        assert_eq!(quantity_of("064", 3456), None);
    }

    #[test]
    fn price_text_fits_a_line() {
        assert_eq!(price_text(prices(Some(1000), Some(500))), "B 10 : S 5");
        assert_eq!(price_text(prices(Some(0), None)), "B free");
        assert_eq!(
            price_text(prices(Some(123_450), Some(100_000))),
            "B1234.50:S1000"
        );
        assert!(same_name("Admin Shop", "adminshop"));
        assert!(!same_name("Admin Shop", "Admin"));
    }
}
