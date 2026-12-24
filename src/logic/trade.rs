//! How much a click trades and what it costs.

use super::money::Cents;

/// The side of the player who clicks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The player pays and gets items.
    Buy,
    /// The player gives items and is paid.
    Sell,
}

/// What a click asks for and what there is.
#[derive(Clone, Copy, Debug)]
pub struct Offer {
    pub side: Side,
    /// The price of `unit` items.
    pub price: Cents,
    pub unit: u32,
    /// How many the click asks for.
    pub wanted: u32,
    /// How many the giving side has.
    pub stock: u32,
    /// How many fit into the receiving side.
    pub room: u32,
    /// What the paying side has; `None`: an admin shop pays anything.
    pub money: Option<Cents>,
    /// Whether less than asked for may be traded.
    pub partial: bool,
    /// The smallest amount of money of the economy.
    pub step: Cents,
}

/// What limits a trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Stock,
    Room,
    Money,
    /// The price of so few items rounds to nothing.
    TooLittle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deal {
    pub amount: u32,
    /// What the buyer pays.
    pub total: Cents,
}

/// What `amount` items cost the buyer (rounded up) or bring the seller (rounded down).
pub fn total(side: Side, price: Cents, unit: u32, amount: u32, step: Cents) -> Option<Cents> {
    let step = i128::from(step.max(1));
    let exact = i128::from(price).checked_mul(i128::from(amount))?;
    let unit = i128::from(unit.max(1)).checked_mul(step)?;
    let steps = match side {
        Side::Buy => (exact + unit - 1) / unit,
        Side::Sell => exact / unit,
    };
    i64::try_from(steps.checked_mul(step)?).ok()
}

/// The most items whose [`total`] the money covers.
fn affordable(side: Side, price: Cents, unit: u32, money: Cents, step: Cents) -> u32 {
    if price <= 0 {
        return u32::MAX;
    }
    let step = i128::from(step.max(1));
    let steps = i128::from(money.max(0)) / step;
    let unit_value = i128::from(unit.max(1)) * step;
    let most = match side {
        Side::Buy => steps * unit_value / i128::from(price),
        Side::Sell => ((steps + 1) * unit_value - 1) / i128::from(price),
    };
    u32::try_from(most).unwrap_or(u32::MAX)
}

pub fn plan(offer: &Offer) -> Result<Deal, Limit> {
    let pays = offer.money.map_or(u32::MAX, |money| {
        affordable(offer.side, offer.price, offer.unit, money, offer.step)
    });
    let limits = [
        (offer.stock, Limit::Stock),
        (offer.room, Limit::Room),
        (pays, Limit::Money),
    ];
    let mut amount = offer.wanted;
    let mut why = Limit::Stock;
    for (most, limit) in limits {
        if most < amount {
            amount = most;
            why = limit;
        }
    }
    if amount == 0 || (!offer.partial && amount < offer.wanted) {
        return Err(why);
    }
    let total = total(offer.side, offer.price, offer.unit, amount, offer.step);
    match total {
        Some(0) if offer.price > 0 => Err(if amount < offer.wanted {
            why
        } else {
            Limit::TooLittle
        }),
        Some(total) => Ok(Deal { amount, total }),
        None => Err(Limit::Money),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::money;

    fn offer(side: Side) -> Offer {
        Offer {
            side,
            price: 1000,
            unit: 64,
            wanted: 64,
            stock: 1000,
            room: 1000,
            money: Some(100_000),
            partial: true,
            step: 1,
        }
    }

    #[test]
    fn a_full_trade_costs_the_sign_price() {
        for side in [Side::Buy, Side::Sell] {
            assert_eq!(
                plan(&offer(side)),
                Ok(Deal {
                    amount: 64,
                    total: 1000
                })
            );
        }
    }

    #[test]
    fn parts_round_against_the_player() {
        let buy = Offer {
            stock: 1,
            ..offer(Side::Buy)
        };
        assert_eq!(
            plan(&buy),
            Ok(Deal {
                amount: 1,
                total: 16
            })
        );
        let sell = Offer {
            stock: 1,
            ..offer(Side::Sell)
        };
        assert_eq!(
            plan(&sell),
            Ok(Deal {
                amount: 1,
                total: 15
            })
        );
    }

    #[test]
    fn a_cheap_sale_of_one_item_is_refused() {
        let sell = Offer {
            price: 1,
            stock: 1,
            ..offer(Side::Sell)
        };
        assert_eq!(plan(&sell), Err(Limit::Stock));
        let asked = Offer {
            price: 1,
            wanted: 1,
            ..offer(Side::Sell)
        };
        assert_eq!(plan(&asked), Err(Limit::TooLittle));
    }

    #[test]
    fn money_room_and_stock_limit_the_amount() {
        let poor = Offer {
            money: Some(500),
            ..offer(Side::Buy)
        };
        assert_eq!(
            plan(&poor),
            Ok(Deal {
                amount: 32,
                total: 500
            })
        );
        let full = Offer {
            room: 3,
            ..offer(Side::Buy)
        };
        assert_eq!(plan(&full).map(|d| d.amount), Ok(3));
        let strict = Offer {
            partial: false,
            ..poor
        };
        assert_eq!(plan(&strict), Err(Limit::Money));
        let broke = Offer {
            money: Some(0),
            ..offer(Side::Sell)
        };
        assert_eq!(plan(&broke), Err(Limit::Money));
        let empty = Offer {
            stock: 0,
            ..offer(Side::Buy)
        };
        assert_eq!(plan(&empty), Err(Limit::Stock));
    }

    #[test]
    fn the_money_is_never_overdrawn() {
        for price in [1, 3, 7, 99, 1000, 12_345] {
            for money in [0, 1, 5, 17, 1000, 99_999] {
                for step in [1, 100] {
                    for side in [Side::Buy, Side::Sell] {
                        let offer = Offer {
                            price,
                            money: Some(money),
                            wanted: 3456,
                            stock: 3456,
                            room: 3456,
                            step,
                            ..offer(side)
                        };
                        if let Ok(deal) = plan(&offer) {
                            assert!(deal.total <= money, "{offer:?} {deal:?}");
                            assert!(deal.total % step == 0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn free_shops_give_without_money() {
        let free = Offer {
            price: 0,
            money: Some(0),
            ..offer(Side::Buy)
        };
        assert_eq!(
            plan(&free),
            Ok(Deal {
                amount: 64,
                total: 0
            })
        );
    }

    #[test]
    fn huge_prices_do_not_overflow() {
        let dear = Offer {
            price: money::MAX_PRICE,
            unit: 1,
            wanted: u32::MAX,
            stock: u32::MAX,
            room: u32::MAX,
            money: None,
            ..offer(Side::Buy)
        };
        assert_eq!(plan(&dear), Err(Limit::Money));
    }
}
