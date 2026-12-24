//! Money as whole cents: parsing, rounding, taxes.

/// An amount in hundredths of the currency.
pub type Cents = i64;

/// The highest price a sign may ask: one billion.
pub const MAX_PRICE: Cents = 100_000_000_000;

/// The word for a price of nothing.
pub const FREE: &str = "free";

/// A price as a player writes it: `12`, `12.5`, `.50` or `free`. No sign, exponent, separator
/// or more than two decimals.
pub fn parse(text: &str) -> Option<Cents> {
    if text.eq_ignore_ascii_case(FREE) {
        return Some(0);
    }
    let (whole, part) = match text.split_once('.') {
        Some((whole, part)) if (1..=2).contains(&part.len()) => (whole, part),
        Some(_) => return None,
        None if text.is_empty() => return None,
        None => (text, ""),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(part) || whole.len() > 12 {
        return None;
    }
    let number = |s: &str| {
        if s.is_empty() {
            Some(0)
        } else {
            s.parse::<i64>().ok()
        }
    };
    let cents = number(part)? * if part.len() == 1 { 10 } else { 1 };
    let total = number(whole)?.checked_mul(100)?.checked_add(cents)?;
    (total <= MAX_PRICE).then_some(total)
}

/// A price as it stands on a sign: `12`, `12.50` or `free`.
pub fn plain(cents: Cents) -> String {
    match (cents, cents % 100) {
        (0, _) => FREE.to_owned(),
        (_, 0) => (cents / 100).to_string(),
        (_, rest) => format!("{}.{rest:02}", cents / 100),
    }
}

/// An amount as text for a player, when the economy plugin cannot format it.
pub fn text(cents: Cents) -> String {
    format!("{}.{:02}", cents / 100, (cents % 100).abs())
}

pub fn to_f64(cents: Cents) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "amounts stay far below 2^53")]
    let value = cents as f64 / 100.0;
    value
}

/// A balance of the economy plugin in whole cents, rounded down; nothing for a broken one.
pub fn from_f64(value: f64) -> Cents {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    // A hair above the value: 0.29 is not quite 29 hundredths in binary.
    let cents = (value * 100.0 + 1e-6).floor().min(9e17);
    #[expect(clippy::cast_possible_truncation, reason = "bounded above")]
    let cents = cents as i64;
    cents
}

/// The smallest amount an economy with `digits` decimals keeps, in cents.
pub fn step(digits: i32) -> Cents {
    match digits {
        0 => 100,
        1 => 10,
        _ => 1,
    }
}

/// `percent` of an amount, in hundredths of a percent, rounded half up to `step`.
pub fn share(amount: Cents, basis_points: u32, step: Cents) -> Cents {
    let step = i128::from(step.max(1));
    let exact = i128::from(amount) * i128::from(basis_points);
    let unit = 10_000 * step;
    let cents = (exact + unit / 2) / unit * step;
    i64::try_from(cents).unwrap_or(amount).clamp(0, amount)
}

/// A percentage of the config as hundredths of a percent.
pub fn basis_points(percent: f64) -> u32 {
    if !percent.is_finite() {
        return 0;
    }
    let points = (percent.clamp(0.0, 100.0) * 100.0).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=10000"
    )]
    let points = points as u32;
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_are_read_strictly() {
        for (text, cents) in [
            ("12", 1200),
            ("12.5", 1250),
            ("12.05", 1205),
            (".5", 50),
            ("0", 0),
            ("FREE", 0),
            ("1000000000", MAX_PRICE),
        ] {
            assert_eq!(parse(text), Some(cents), "{text}");
        }
        for text in [
            "",
            ".",
            "-1",
            "+1",
            "1e5",
            "NaN",
            "inf",
            "1,5",
            "1.005",
            "5.",
            "1000000000.01",
            "99999999999999999999",
            " 1",
            "0x10",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn prices_are_written_shortly() {
        assert_eq!(plain(1200), "12");
        assert_eq!(plain(1250), "12.50");
        assert_eq!(plain(5), "0.05");
        assert_eq!(plain(0), "free");
        assert_eq!(text(1200), "12.00");
    }

    #[test]
    fn balances_round_down() {
        assert_eq!(from_f64(0.29), 29);
        assert_eq!(from_f64(10.999), 1099);
        assert_eq!(from_f64(f64::NAN), 0);
        assert_eq!(from_f64(-5.0), 0);
        assert_eq!(from_f64(f64::INFINITY), 0);
        assert!((to_f64(1205) - 12.05).abs() < 1e-9);
    }

    #[test]
    fn taxes_never_exceed_the_amount() {
        assert_eq!(share(1000, 500, 1), 50);
        assert_eq!(share(1, 4999, 1), 0);
        assert_eq!(share(1, 5000, 1), 1);
        assert_eq!(share(250, 5000, 100), 100);
        assert_eq!(share(50, 10_000, 100), 50);
        assert_eq!(basis_points(2.5), 250);
        assert_eq!(basis_points(-3.0), 0);
        assert_eq!(basis_points(250.0), 10_000);
        assert_eq!(basis_points(f64::NAN), 0);
    }
}
