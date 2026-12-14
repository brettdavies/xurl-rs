//! The `cost` of a run: what its requests bill under X's pay-per-use pricing,
//! as the documents that close stderr carry it and as text output says it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use xdk::api::pricing::{
    LoadedRateCard, PricedRequest, RateCardUnavailable, RateUnit, RequestLog, RequestUnits,
    UnavailableReason, cached_rate_card, load_rate_card, price_units,
};

use crate::cli::envelope::{Cost, CostLine, CostRates, CostRequest, CostUnavailable};
use crate::cli::hints::COST_DOCS;

/// What the rate card fetch sends as its `User-Agent`.
const RATES_USER_AGENT: &str = "xr (+https://github.com/brettdavies/xurl-rs)";

/// The rate card's cache file, kept in the token store's directory.
const CACHE_FILE: &str = "x-api-rates.json";

const SECONDS_PER_HOUR: u64 = 60 * 60;
const SECONDS_PER_DAY: u64 = 24 * SECONDS_PER_HOUR;

/// What one run prices its requests with, and the `cost` it has yet to write.
/// Clones share one ledger, as the clones of an [`OutputConfig`] do.
///
/// [`OutputConfig`]: super::OutputConfig
#[derive(Clone, Debug, Default)]
pub struct Ledger(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    log: RequestLog,
    /// Where the card is fetched from; `None` fetches nothing.
    url: Option<String>,
    cache: PathBuf,
    pending: Option<Cost>,
}

impl Ledger {
    /// A ledger that prices from `url`, `None` for nowhere.
    pub(crate) fn fetching_from(url: Option<String>) -> Self {
        let ledger = Self::default();
        ledger.lock().url = url;
        ledger
    }

    /// Keeps the card beside the token store at `store`.
    pub(crate) fn keep_beside(&self, store: &Path) {
        self.lock().cache = store.with_file_name(CACHE_FILE);
    }

    /// The log the run's clients record into.
    pub(crate) fn log(&self) -> RequestLog {
        self.lock().log.clone()
    }

    /// Prices what the run sent, loading the card first. A run that failed
    /// has a `cost` only when some request was billed before it did.
    pub(crate) async fn settle(&self, failed: bool) {
        let units = self.log().take();
        if units.is_empty() || (failed && !units.iter().any(billed)) {
            return;
        }
        let (url, cache) = self.source();
        let card = load_rate_card(url.as_deref(), &cache, RATES_USER_AGENT).await;
        self.lock().pending = Some(priced("estimate", &units, card));
    }

    /// Prices a dry run's requests from the cached card. Nothing is fetched.
    pub(crate) async fn quote(&self, units: &[RequestUnits]) {
        if units.is_empty() {
            return;
        }
        let (url, cache) = self.source();
        let card = match url {
            // Turned off: the loader says so without touching the cache.
            None => load_rate_card(None, &cache, RATES_USER_AGENT).await,
            Some(_) => cached_rate_card(&cache),
        };
        self.lock().pending = Some(priced("quote", units, card));
    }

    /// The `cost` settled or quoted and not yet written.
    pub(crate) fn take(&self) -> Option<Cost> {
        self.lock().pending.take()
    }

    fn source(&self) -> (Option<String>, PathBuf) {
        let state = self.lock();
        (state.url.clone(), state.cache.clone())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether X may bill something for the request: every request the pricing
/// table does not say bills nothing, one with no price row included.
fn billed(units: &RequestUnits) -> bool {
    units.lines.as_ref().is_none_or(|lines| !lines.is_empty())
}

fn priced(
    basis: &str,
    units: &[RequestUnits],
    card: Result<LoadedRateCard, RateCardUnavailable>,
) -> Cost {
    let loaded = card.as_ref().ok();
    let estimate = price_units(units, loaded.map(|loaded| &loaded.card));
    Cost {
        basis: basis.to_string(),
        currency: "USD".to_string(),
        total: estimate.total_micros.map(dollars),
        requests: estimate.requests.into_iter().map(request).collect(),
        rates: loaded.map(|loaded| CostRates {
            as_of: loaded.card.as_of.clone(),
            source: loaded.card.source.clone(),
            age_secs: loaded.age.as_secs(),
            stale: loaded.stale.then_some(true),
        }),
        unavailable: card.err().map(|unavailable| CostUnavailable {
            reason: unavailable.reason.as_str().to_string(),
            message: explained(&unavailable),
            docs: COST_DOCS.to_string(),
        }),
    }
}

fn request(priced: PricedRequest) -> CostRequest {
    // An empty list says X bills nothing, so a request no row covers has none.
    let lines = (priced.unpriced.is_none() || !priced.lines.is_empty()).then(|| {
        priced
            .lines
            .into_iter()
            .map(|line| CostLine {
                row: line.row.to_string(),
                unit: line.unit.as_str().to_string(),
                count: line.count,
                amount: line.amount_micros.map(dollars),
                unpriced: line.unpriced.map(|why| why.as_str().to_string()),
            })
            .collect()
    });
    CostRequest {
        method: priced.method,
        endpoint: priced.endpoint,
        lines,
        unpriced: priced.unpriced.map(|why| why.as_str().to_string()),
    }
}

/// `micros` millionths of a dollar with the fewest decimals that are exact,
/// and at least three.
fn dollars(micros: u64) -> String {
    let mut fraction = format!("{:06}", micros % 1_000_000);
    while fraction.len() > 3 && fraction.ends_with('0') {
        fraction.pop();
    }
    format!("{}.{fraction}", micros / 1_000_000)
}

/// The line text output prints for a run's estimate; none when the caller
/// turned pricing off.
pub(super) fn estimate_line(cost: &Cost) -> Option<String> {
    let requests = counted(cost.requests.len() as u64, "request");
    match (&cost.total, &cost.rates) {
        (Some(_), Some(rates)) if none_priced(cost) => Some(format!(
            "cost: not priced, {requests} (no price in X rates as of {})",
            printable(&rates.as_of)
        )),
        (Some(total), Some(rates)) => Some(format!(
            "cost: ~${total} for {requests} (est., X rates as of {}){}",
            printable(&rates.as_of),
            caveats(cost)
        )),
        _ => unavailable_cause(cost)
            .map(|cause| format!("cost: not priced, {requests} (rate card unavailable: {cause})")),
    }
}

/// The sentence a dry run's text summary carries for its quote.
pub(super) fn quote_sentence(cost: &Cost) -> Option<String> {
    let requests = counted(cost.requests.len() as u64, "request");
    match &cost.total {
        Some(_) if none_priced(cost) => Some(format!(
            "The cost is unknown for {requests}: the rate card has no price."
        )),
        Some(total) => {
            // The amount is a ceiling only when it leaves nothing out.
            let ceiling = match left_out(cost) {
                (0, 0) => "at most ",
                _ => "",
            };
            Some(format!(
                "Would cost {ceiling}~${total} for {requests}{}.",
                caveats(cost)
            ))
        }
        None => unavailable_cause(cost).map(|cause| {
            format!("The cost is unknown for {requests} (rate card unavailable: {cause}).")
        }),
    }
}

/// Why no card priced the run, as text says it; none when the caller turned
/// pricing off.
fn unavailable_cause(cost: &Cost) -> Option<String> {
    let unavailable = cost.unavailable.as_ref()?;
    (unavailable.reason != UnavailableReason::FetchingOff.as_str())
        .then(|| printable(&unavailable.message))
}

/// Whether no request has a price, so that a total of zero would read as free.
fn none_priced(cost: &Cost) -> bool {
    cost.requests.iter().all(|r| r.unpriced.is_some())
}

/// The loader's cause, with what a caller of `xr` can do about it.
fn explained(unavailable: &RateCardUnavailable) -> String {
    let hint = match unavailable.reason {
        UnavailableReason::FetchingOff => return unavailable.message.clone(),
        UnavailableReason::NotCached => "a run that sends a request fetches it",
        _ => "XURL_RATES_URL names where it comes from",
    };
    format!("{}; {hint}", unavailable.message)
}

/// The requests with no price, and the resources on unpriced lines. A line
/// billed per request is a write, and no resource.
fn left_out(cost: &Cost) -> (usize, u64) {
    let requests = cost
        .requests
        .iter()
        .filter(|r| r.unpriced.is_some())
        .count();
    let resources = cost
        .requests
        .iter()
        .flat_map(|r| r.lines.iter().flatten())
        .filter(|line| line.unpriced.is_some() && line.unit == RateUnit::Resource.as_str())
        .map(|line| line.count)
        .fold(0, u64::saturating_add);
    (requests, resources)
}

/// What qualifies a total: requests and resources it leaves out, and a card
/// past its age.
fn caveats(cost: &Cost) -> String {
    let mut caveats = String::new();
    let (unpriced, resources) = left_out(cost);
    if unpriced > 0 {
        caveats.push_str(&format!(
            ", {} unpriced",
            counted(unpriced as u64, "request")
        ));
    }
    if resources > 0 {
        caveats.push_str(&format!(", {} unpriced", counted(resources, "resource")));
    }
    if let Some(rates) = cost
        .rates
        .as_ref()
        .filter(|rates| rates.stale == Some(true))
    {
        let age = if rates.age_secs >= SECONDS_PER_DAY {
            counted(rates.age_secs / SECONDS_PER_DAY, "day")
        } else {
            counted(rates.age_secs / SECONDS_PER_HOUR, "hour")
        };
        caveats.push_str(&format!(", rates {age} old"));
    }
    caveats
}

fn counted(count: u64, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

/// `text` from the rate card or a failed fetch, safe to print on a terminal.
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::dollars;

    #[test]
    fn an_amount_keeps_three_decimals_and_as_many_more_as_are_exact() {
        for (micros, written) in [
            (0, "0.000"),
            (200_000, "0.200"),
            (25_000, "0.025"),
            (1_500, "0.0015"),
            (1, "0.000001"),
            (7_530_000, "7.530"),
        ] {
            assert_eq!(dollars(micros), written);
        }
    }
}
