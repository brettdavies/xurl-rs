//! Units priced with a rate card.

use super::card::{RateCard, RateUnit};
use super::log::{RequestUnits, UnconfirmedOwner, UnitLine};

/// The row an owned read takes.
const OWNED_READS: &str = "Owned Reads";

/// What a run's requests cost: an upper bound across runs, since X bills a
/// resource once a day and only one run's repeats are known here.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Estimate {
    /// The sum of the priced lines in millionths of a dollar; `None`
    /// without a rate card.
    pub total_micros: Option<u64>,
    /// One entry per request, in the order given.
    pub requests: Vec<PricedRequest>,
}

/// One request's price.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PricedRequest {
    /// The request's method.
    pub method: String,
    /// The endpoint, as [`RequestUnits::endpoint`] names it.
    pub endpoint: String,
    /// One line per row billed; empty when the request bills nothing or no
    /// pricing row covers it.
    pub lines: Vec<PricedLine>,
    /// Why the request has no price: no row covers it, or the card lacks
    /// every row it bills.
    pub unpriced: Option<Unpriced>,
    /// Set when the request read the signed-in account's own data on an
    /// endpoint the card lists under Owned Reads, and took the normal rate
    /// because that account is not the recorded owner.
    pub unconfirmed_owner: Option<UnconfirmedOwner>,
}

/// One row's part of a request's price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct PricedLine {
    /// The row, spelled as X's pricing page spells it.
    pub row: &'static str,
    /// Whether the row prices a resource or a request.
    pub unit: RateUnit,
    /// How many of that unit.
    pub count: u64,
    /// `count` times the row's price, in millionths of a dollar; `None`
    /// without a rate card, or when [`Self::unpriced`] says why.
    pub amount_micros: Option<u64>,
    /// Why the line has no price while the rest of its request has one.
    pub unpriced: Option<Unpriced>,
}

/// Why a request, or one line of it, has no price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Unpriced {
    /// No pricing row covers the endpoint.
    NoRow,
    /// A row the request bills is not in the rate card.
    RowNotInCard,
}

impl Unpriced {
    /// The stable kebab-case word `xr`'s `cost` object carries.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoRow => "no-row",
            Self::RowNotInCard => "row-not-in-card",
        }
    }
}

/// Prices `units` with `card`. Without a card every line keeps its row and
/// count and carries no amount.
#[must_use]
pub fn price_units(units: &[RequestUnits], card: Option<&RateCard>) -> Estimate {
    let requests: Vec<PricedRequest> = units.iter().map(|request| price(request, card)).collect();
    let total_micros = card.map(|_| {
        requests
            .iter()
            .flat_map(|request| &request.lines)
            .filter_map(|line| line.amount_micros)
            .fold(0, u64::saturating_add)
    });
    Estimate {
        total_micros,
        requests,
    }
}

fn price(request: &RequestUnits, card: Option<&RateCard>) -> PricedRequest {
    let priced = |lines, unpriced| PricedRequest {
        method: request.method.clone(),
        endpoint: request.endpoint.clone(),
        lines,
        unpriced,
        unconfirmed_owner: request
            .unconfirmed_owner
            .clone()
            .filter(|_| card.is_some_and(|card| card.is_owned_endpoint(&request.endpoint))),
    };
    let Some(billed) = &request.lines else {
        return priced(Vec::new(), Some(Unpriced::NoRow));
    };
    let mut lines: Vec<PricedLine> = Vec::new();
    for line in billed {
        let line = price_line(line, &request.endpoint, card);
        match lines.iter_mut().find(|held| held.row == line.row) {
            Some(held) => {
                held.count = held.count.saturating_add(line.count);
                held.amount_micros = held
                    .amount_micros
                    .zip(line.amount_micros)
                    .map(|(a, b)| a.saturating_add(b));
            }
            None => lines.push(line),
        }
    }
    if !lines.is_empty() && lines.iter().all(|line| line.unpriced.is_some()) {
        return priced(lines, Some(Unpriced::RowNotInCard));
    }
    priced(lines, None)
}

/// The line with its price; without one when a loaded card lacks its row.
fn price_line(line: &UnitLine, endpoint: &str, card: Option<&RateCard>) -> PricedLine {
    let mut row = line.row;
    let price = card.map(|card| {
        if line.own_data && card.is_owned_endpoint(endpoint) {
            row = OWNED_READS;
            Some(card.owned_price_micros())
        } else {
            card.rate(row).map(|rate| rate.price_micros)
        }
    });
    PricedLine {
        row,
        unit: line.unit,
        count: line.count,
        amount_micros: price
            .flatten()
            .map(|price| price.saturating_mul(line.count)),
        unpriced: matches!(price, Some(None)).then_some(Unpriced::RowNotInCard),
    }
}
