//! What the requests a client sends are estimated to cost under X's
//! pay-per-use pricing.
//!
//! X bills a read per resource it returns and a write per request. A
//! [`crate::api::Client`] handed a [`RequestLog`] records into it what each
//! request it sends bills, which needs no prices and sends nothing. A [`RateCard`]
//! holds the price of each row X's pricing page names, [`load_rate_card`]
//! fetches the copy the repository publishes and keeps it in a cache file
//! the caller names, and [`price_units`] turns recorded or quoted units into
//! an [`Estimate`].

mod card;
mod client;
mod estimate;
mod links;
mod loader;
mod log;
mod quote;
mod rows;
mod target;

use serde::{Deserialize, Serialize};

pub use card::{RATE_CARD_FORMAT, RATE_CARD_MAX_BYTES, Rate, RateCard, RateUnit};
pub use estimate::{Estimate, PricedLine, PricedRequest, Unpriced, price_units};
pub use loader::{
    DEFAULT_RATES_URL, LoadedRateCard, RATE_CARD_MAX_AGE, cached_rate_card, load_rate_card,
};
pub(crate) use log::Answer;
pub use log::{RequestLog, RequestUnits, UnconfirmedOwner, UnconfirmedReason, UnitLine};
pub use rows::{endpoint_rows, owned_comparison_rows, owned_include_endpoints};

/// Target of the event a rate card cache that cannot be written emits.
pub const PRICING_TARGET: &str = "xdk::pricing";

/// Why no rate card is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum UnavailableReason {
    /// The caller turned fetching off.
    FetchingOff,
    /// The fetch failed or answered with a status other than 200.
    FetchFailed,
    /// The fetched card is not one this build reads.
    CardInvalid,
    /// Only the cache was read and it holds no card.
    NotCached,
}

impl UnavailableReason {
    /// The stable kebab-case word `xr`'s `cost` object carries.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FetchingOff => "fetching-off",
            Self::FetchFailed => "fetch-failed",
            Self::CardInvalid => "card-invalid",
            Self::NotCached => "not-cached",
        }
    }
}

/// No rate card, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RateCardUnavailable {
    /// The class of the cause.
    pub reason: UnavailableReason,
    /// The cause, such as the fetch error or the refused field.
    pub message: String,
}

impl std::fmt::Display for RateCardUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "rate card unavailable: {}", self.message)
    }
}

impl std::error::Error for RateCardUnavailable {}
