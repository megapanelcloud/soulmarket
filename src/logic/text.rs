//! Patterns with `%s` and `%1$s`, as in the language files.

/// Puts the arguments into the pattern; `%%` is a percent sign.
pub fn fill(pattern: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut next = 0;
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('s') => {
                out.push_str(args.get(next).copied().unwrap_or_default());
                next += 1;
            }
            Some(d) if d.is_ascii_digit() => {
                let mut number = d.to_digit(10).unwrap_or(0) as usize;
                while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                    number = number.saturating_mul(10).saturating_add(d as usize);
                    chars.next();
                }
                if chars.next_if_eq(&'$').is_some() && chars.next_if_eq(&'s').is_some() {
                    let arg = number.checked_sub(1).and_then(|n| args.get(n));
                    out.push_str(arg.copied().unwrap_or_default());
                }
            }
            Some(other) => out.extend(['%', other]),
            None => out.push('%'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_go_in_order_or_by_number() {
        assert_eq!(fill("Buy %s for %s", &["1", "$2"]), "Buy 1 for $2");
        assert_eq!(fill("%2$s: %1$s", &["a", "b"]), "b: a");
        assert_eq!(fill("100%% %s", &[]), "100% ");
        assert_eq!(fill("50% off", &[]), "50% off");
    }
}
