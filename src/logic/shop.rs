//! What a shop sign carries in its data. The text on the sign is only for reading.

use serde::{Deserialize, Serialize};

use super::money::{self, Cents};
use super::sign::Prices;

/// Who a shop belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Owner {
    /// Endless stock and money.
    Admin,
    /// A player by UUID; the name is what the sign shows.
    Player { id: String, name: String },
}

impl Owner {
    /// The owning player; `None` for an admin shop.
    pub fn id(&self) -> Option<&str> {
        match self {
            Owner::Admin => None,
            Owner::Player { id, .. } => Some(id),
        }
    }
}

/// A sign keeps its data as one text of NBT, which holds 65,535 bytes: a longer one is saved
/// empty, and the shop is gone after the next start.
const MAX_DATA: usize = 65_535;
/// Room for what is added after the item is chosen: the shown item, the fee and its account.
const ADDED_LATER: usize = 200;

/// The bytes a text takes in NBT, which writes Java's modified UTF-8.
fn nbt_len(text: &str) -> usize {
    text.chars()
        .map(|c| match c {
            '\0' => 2,
            c if c.len_utf8() == 4 => 6,
            c => c.len_utf8(),
        })
        .sum()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shop {
    pub owner: Owner,
    pub quantity: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buy: Option<Cents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sell: Option<Cents>,
    /// The item as SNBT with a count of 1; `None` until the owner clicks with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// The container from the sign; `None` for an admin shop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<(i32, i32, i32)>,
    /// The creation fee that was paid.
    #[serde(default)]
    pub fee: Cents,
    /// The account the fee went to; `None`: nobody's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fee_account: Option<String>,
    /// The entity that shows the item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}

impl Shop {
    pub fn prices(&self) -> Prices {
        Prices {
            buy: self.buy,
            sell: self.sell,
        }
    }

    pub fn owner_id(&self) -> Option<&str> {
        self.owner.id()
    }

    pub fn encode(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Whether the data of the shop, its item included, can be kept on a sign.
    pub fn fits_sign(&self) -> bool {
        self.encode()
            .is_ok_and(|text| nbt_len(&text) <= MAX_DATA - ADDED_LATER)
    }

    /// The shop of a sign's data; `None` for data that is broken or out of range, which then
    /// is an ordinary sign.
    pub fn decode(text: &str, max_quantity: u32) -> Option<Shop> {
        let shop: Shop = serde_json::from_str(text).ok()?;
        let price_fine = |p: Option<Cents>| p.is_none_or(|p| (0..=money::MAX_PRICE).contains(&p));
        let near = |(x, y, z): (i32, i32, i32)| x.abs() + y.abs() + z.abs() == 1;
        let fine = (1..=max_quantity.max(3456)).contains(&shop.quantity)
            && price_fine(shop.buy)
            && price_fine(shop.sell)
            && (shop.buy.is_some() || shop.sell.is_some())
            && shop.fee >= 0
            && shop.container.is_none_or(near);
        fine.then_some(shop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shop() -> Shop {
        Shop {
            owner: Owner::Player {
                id: "00000000-0000-0000-0000-000000000001".to_owned(),
                name: "Alex".to_owned(),
            },
            quantity: 64,
            buy: Some(1000),
            sell: None,
            item: Some("{id:\"minecraft:stone\",count:1}".to_owned()),
            container: Some((0, 0, -1)),
            fee: 0,
            fee_account: None,
            display: None,
        }
    }

    #[test]
    fn data_round_trips() {
        let text = shop().encode().unwrap();
        assert_eq!(Shop::decode(&text, 3456), Some(shop()));
    }

    #[test]
    fn an_item_too_large_for_a_sign_is_noticed() {
        let with = |item: String| Shop {
            item: Some(item),
            ..shop()
        };
        assert!(shop().fits_sign());
        assert!(with("a".repeat(60_000)).fits_sign());
        assert!(!with("a".repeat(65_400)).fits_sign());
        // Six bytes each in NBT, four in Rust.
        assert!(with("\u{1F600}".repeat(10_000)).fits_sign());
        assert!(!with("\u{1F600}".repeat(11_000)).fits_sign());
        // Quotes are escaped in the data and take two.
        assert!(!with("\"".repeat(33_000)).fits_sign());
    }

    #[test]
    fn a_shop_of_an_older_version_is_read() {
        let text = shop()
            .encode()
            .unwrap()
            .replacen('{', "{\"locked\":true,", 1);
        assert_eq!(Shop::decode(&text, 3456), Some(shop()));
    }

    #[test]
    fn nonsense_is_no_shop() {
        let change = |f: fn(&mut Shop)| {
            let mut s = shop();
            f(&mut s);
            Shop::decode(&s.encode().unwrap(), 3456)
        };
        assert_eq!(change(|s| s.quantity = 0), None);
        assert_eq!(change(|s| s.quantity = 100_000), None);
        assert_eq!(change(|s| s.buy = Some(-1)), None);
        assert_eq!(change(|s| s.buy = None), None);
        assert_eq!(change(|s| s.container = Some((5, 0, 0))), None);
        assert_eq!(Shop::decode("{}", 3456), None);
        assert_eq!(Shop::decode("not json", 3456), None);
    }
}
