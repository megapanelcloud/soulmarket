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
