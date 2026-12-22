//! What roads cost, as each provider writes it.

use crate::online::{Money, Toll};

/// How many digits a currency has behind the point, by ISO 4217 as of 2026: 2 for all but these.
fn decimals(currency: &str) -> u32 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX"
        | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        "CLF" | "UYW" => 4,
        _ => 2,
    }
}

/// So many whole ones and billionths of a currency, rounded up. None if it is below nought or no currency.
pub(crate) fn money(units: i64, nanos: i64, currency: &str) -> Option<Money> {
    let known = currency.len() == 3 && currency.bytes().all(|b| b.is_ascii_uppercase());
    if !known || units < 0 || !(0..1_000_000_000).contains(&nanos) {
        return None;
    }
    let scale = 10_i64.pow(decimals(currency));
    let part = (nanos * scale).div_euclid(1_000_000_000)
        + i64::from((nanos * scale).rem_euclid(1_000_000_000) > 0);
    Some(Money {
        amount: units.checked_mul(scale)?.checked_add(part)?,
        currency: currency.to_owned(),
    })
}

/// What two parts of a way cost together.
pub(crate) fn both(one: Toll, two: Toll) -> Toll {
    match (one, two) {
        (Toll::Unsaid, _) | (_, Toll::Unsaid) => Toll::Unsaid,
        (Toll::Free, other) | (other, Toll::Free) => other,
        (Toll::Costs(mut one), Toll::Costs(two)) => {
            // A part nobody knows the price of makes the sum unknown.
            if one.is_empty() || two.is_empty() {
                return Toll::Costs(Vec::new());
            }
            for money in two {
                match one.iter_mut().find(|m| m.currency == money.currency) {
                    Some(sum) => sum.amount = sum.amount.saturating_add(money.amount),
                    None => one.push(money),
                }
            }
            Toll::Costs(one)
        }
    }
}
