//! Item names as players write and read them.

/// `minecraft:iron_ingot` as `Iron Ingot`.
pub fn pretty(key: &str) -> String {
    let path = key.split_once(':').map_or(key, |(_, path)| path);
    let mut out = String::with_capacity(path.len());
    for word in path.split('_').filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

/// A name in at most `width` characters: long words are cut, the longest first.
pub fn fit(name: &str, width: usize) -> String {
    let mut words: Vec<Vec<char>> = name.split(' ').map(|w| w.chars().collect()).collect();
    let length = |words: &[Vec<char>]| {
        words.iter().map(Vec::len).sum::<usize>() + words.len().saturating_sub(1)
    };
    while length(&words) > width {
        let Some(longest) = words
            .iter_mut()
            .max_by_key(|w| w.len())
            .filter(|w| w.len() > 3)
        else {
            break;
        };
        longest.pop();
    }
    let joined: Vec<String> = words.iter().map(|w| w.iter().collect()).collect();
    joined.join(" ").chars().take(width).collect()
}

fn path(key: &str) -> &str {
    key.strip_prefix("minecraft:").unwrap_or(key)
}

/// What an item line names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found<'a> {
    One(&'a str),
    /// Several items fit; the first few of them.
    Several(Vec<&'a str>),
    None,
}

/// The item a player means: the full name, spaces and underscores aside, or the beginning of
/// every word (`Ir Ing`). Words that only begin a longer name (`Iron`) are answered with what
/// they may mean, never with a choice made for the player.
pub fn find<'a>(query: &str, keys: &'a [String]) -> Found<'a> {
    let query = query.trim().to_lowercase();
    let query = query.strip_prefix("minecraft:").unwrap_or(&query);
    let squashed = |s: &str| s.replace([' ', '_'], "");
    let wanted = squashed(query);
    if wanted.is_empty() {
        return Found::None;
    }
    if let Some(key) = keys.iter().find(|k| squashed(path(k)) == wanted) {
        return Found::One(key);
    }
    let words: Vec<&str> = query.split([' ', '_']).filter(|w| !w.is_empty()).collect();
    let begins = |key: &'a str| {
        let names: Vec<&str> = path(key).split('_').collect();
        names.len() >= words.len() && names.iter().zip(&words).all(|(n, w)| n.starts_with(w))
    };
    let mut found: Vec<&str> = keys
        .iter()
        .map(String::as_str)
        .filter(|k| begins(k))
        .collect();
    let complete = |key: &str| path(key).split('_').count() == words.len();
    if found.iter().any(|k| complete(k)) {
        found.retain(|k| complete(k));
        if let [only] = found[..] {
            return Found::One(only);
        }
    }
    if found.is_empty() {
        return Found::None;
    }
    found.sort_by_key(|k| (k.len(), *k));
    found.truncate(3);
    Found::Several(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Vec<String> {
        [
            "minecraft:iron_ingot",
            "minecraft:iron_nugget",
            "minecraft:stone",
            "minecraft:stone_bricks",
            "minecraft:waxed_weathered_cut_copper_stairs",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    #[test]
    fn names_are_found_in_many_spellings() {
        let keys = keys();
        for query in [
            "Iron Ingot",
            "iron_ingot",
            "IronIngot",
            "minecraft:iron_ingot",
            "ir ing",
        ] {
            assert_eq!(
                find(query, &keys),
                Found::One("minecraft:iron_ingot"),
                "{query}"
            );
        }
        assert_eq!(find("Stone", &keys), Found::One("minecraft:stone"));
        assert_eq!(
            find("Iron", &keys),
            Found::Several(vec!["minecraft:iron_ingot", "minecraft:iron_nugget"]),
            "one word does not name two"
        );
        assert_eq!(find("i n", &keys), Found::One("minecraft:iron_nugget"));
        assert!(matches!(find("Ir", &keys), Found::Several(_)));
        assert!(matches!(find("iron i", &keys), Found::One(_)));
        assert!(matches!(find("i i", &keys), Found::One(_)));
        assert_eq!(find("", &keys), Found::None);
        assert_eq!(find("dirt", &keys), Found::None);
    }

    #[test]
    fn a_cut_name_finds_its_item_again() {
        let keys = keys();
        let key = "minecraft:waxed_weathered_cut_copper_stairs";
        let short = fit(&pretty(key), 40);
        assert_eq!(short, "Waxed Weathered Cut Copper Stairs");
        let cut = fit(&pretty(key), 20);
        assert!(cut.chars().count() <= 20, "{cut}");
        assert_eq!(find(&cut, &keys), Found::One(key));
        assert_eq!(fit("Iron Ingot", 15), "Iron Ingot");
    }
}
