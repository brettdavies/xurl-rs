//! The rate card: what each row of X's pricing page costs, read from the
//! JSON file the repository's daily job assembles from that page.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::{RateCardUnavailable, UnavailableReason};

/// The card format this library reads; a card of another format is refused.
pub const RATE_CARD_FORMAT: u64 = 1;

/// The largest card the library reads.
pub const RATE_CARD_MAX_BYTES: usize = 256 * 1024;

/// What one unit of a row counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum RateUnit {
    /// Each resource a response returns.
    Resource,
    /// Each request.
    Request,
}

impl RateUnit {
    /// The word the rate card and `xr`'s `cost` object use for the unit.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Resource => "resource",
            Self::Request => "request",
        }
    }
}

/// The price of one unit of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rate {
    /// What one unit counts.
    pub unit: RateUnit,
    /// Price of one unit in millionths of a US dollar.
    pub price_micros: u64,
}

/// A parsed rate card.
///
/// Prices are integers in millionths of a US dollar, so sums of them are
/// exact.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RateCard {
    /// Where the rows were read from.
    pub source: String,
    /// The UTC date (`YYYY-MM-DD`) the rows last changed.
    pub as_of: String,
    rows: BTreeMap<String, Rate>,
    owned_price_micros: u64,
    owned_endpoints: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    #[serde(rename = "format_version")]
    _format_version: u64,
    source: String,
    as_of: String,
    reads: Vec<WireRow>,
    writes: Vec<WireRow>,
    owned_reads: WireOwned,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRow {
    row: String,
    unit: RateUnit,
    price: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireOwned {
    price: String,
    endpoints: Vec<String>,
}

impl RateCard {
    /// Parses a card from its JSON bytes.
    ///
    /// # Errors
    ///
    /// Returns [`UnavailableReason::CardInvalid`] naming what is wrong: a
    /// body over [`RATE_CARD_MAX_BYTES`], a format version other than
    /// [`RATE_CARD_FORMAT`], a key the format does not have, a price that is
    /// not a decimal string, or a row named twice.
    pub fn parse(bytes: &[u8]) -> Result<Self, RateCardUnavailable> {
        if bytes.len() > RATE_CARD_MAX_BYTES {
            return Err(too_large());
        }
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| invalid(format!("not JSON: {e}")))?;
        let version = value
            .get("format_version")
            .and_then(serde_json::Value::as_u64);
        if version != Some(RATE_CARD_FORMAT) {
            return Err(invalid(format!(
                "format_version is {}, and this build reads {RATE_CARD_FORMAT}",
                value
                    .get("format_version")
                    .map_or_else(|| "missing".to_string(), serde_json::Value::to_string)
            )));
        }
        let wire: Wire = serde_json::from_value(value).map_err(|e| invalid(e.to_string()))?;
        let mut rows = BTreeMap::new();
        for entry in wire.reads.into_iter().chain(wire.writes) {
            let price_micros = micros(&entry.price).ok_or_else(|| {
                invalid(format!(
                    "row \"{}\" has price \"{}\", which is not a decimal amount",
                    entry.row, entry.price
                ))
            })?;
            let rate = Rate {
                unit: entry.unit,
                price_micros,
            };
            if rows.insert(entry.row.clone(), rate).is_some() {
                return Err(invalid(format!("row \"{}\" is listed twice", entry.row)));
            }
        }
        let owned_price_micros = micros(&wire.owned_reads.price).ok_or_else(|| {
            invalid(format!(
                "owned_reads has price \"{}\", which is not a decimal amount",
                wire.owned_reads.price
            ))
        })?;
        Ok(Self {
            source: wire.source,
            as_of: wire.as_of,
            rows,
            owned_price_micros,
            owned_endpoints: wire.owned_reads.endpoints.into_iter().collect(),
        })
    }

    /// The rate of the row X's pricing page names `row`.
    #[must_use]
    pub fn rate(&self, row: &str) -> Option<Rate> {
        self.rows.get(row).copied()
    }

    /// The price of one resource read from the caller's own data, in
    /// millionths of a US dollar.
    #[must_use]
    pub fn owned_price_micros(&self) -> u64 {
        self.owned_price_micros
    }

    /// Whether X reads the path template `endpoint` at the owned price when
    /// its `{id}` is the signed-in user.
    #[must_use]
    pub fn is_owned_endpoint(&self, endpoint: &str) -> bool {
        self.owned_endpoints.contains(endpoint)
    }

    /// The path templates of the owned reads, in order.
    pub fn owned_endpoints(&self) -> impl Iterator<Item = &str> {
        self.owned_endpoints.iter().map(String::as_str)
    }
}

pub(super) fn too_large() -> RateCardUnavailable {
    invalid(format!(
        "the card is larger than {} KiB",
        RATE_CARD_MAX_BYTES / 1024
    ))
}

fn invalid(message: String) -> RateCardUnavailable {
    RateCardUnavailable {
        reason: UnavailableReason::CardInvalid,
        message,
    }
}

/// Millionths of a dollar in a decimal amount with at most six decimals.
fn micros(price: &str) -> Option<u64> {
    let (whole, fraction) = price.split_once('.').unwrap_or((price, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let point_without_digits = price.contains('.') && fraction.is_empty();
    if whole.is_empty() || point_without_digits || fraction.len() > 6 {
        return None;
    }
    if !digits(whole) || !digits(fraction) {
        return None;
    }
    let fraction: u64 = format!("{fraction:0<6}").parse().ok()?;
    whole
        .parse::<u64>()
        .ok()?
        .checked_mul(1_000_000)?
        .checked_add(fraction)
}

#[cfg(test)]
mod tests {
    use super::micros;

    #[test]
    fn a_decimal_amount_reads_as_millionths_of_a_dollar() {
        for (price, expected) in [
            ("0.005", Some(5_000)),
            ("0.200", Some(200_000)),
            ("1", Some(1_000_000)),
            ("0.000001", Some(1)),
            ("", None),
            (".5", None),
            ("5.", None),
            ("$0.005", None),
            ("-1", None),
            ("1e3", None),
            ("0.0000001", None),
            ("99999999999999999999", None),
        ] {
            assert_eq!(micros(price), expected, "price {price:?}");
        }
    }
}
