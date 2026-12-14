//! Fetching the rate card and keeping it in a cache file.
//!
//! The cache holds the card with the time it was fetched and the `ETag` it
//! came with, the last failed fetch with its time and cause, so a host that
//! drops packets costs one timeout an hour and not one per load, and the URL
//! both came from.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::card::too_large;
use super::{
    PRICING_TARGET, RATE_CARD_MAX_BYTES, RateCard, RateCardUnavailable, UnavailableReason,
};
use crate::auth::cause_chain;
use crate::store::{create_store_dir, write_atomically};

/// Where the published rate card is: the copy on the repository's `main`
/// branch.
pub const DEFAULT_RATES_URL: &str =
    "https://raw.githubusercontent.com/brettdavies/xurl-rs/main/pricing/x-api-rates.json";

/// How long a fetched card serves before a load fetches again.
pub const RATE_CARD_MAX_AGE: Duration = Duration::from_secs(8 * 60 * 60);

/// How long after a failed fetch a load sends none.
const FETCH_HOLD: Duration = Duration::from_secs(60 * 60);

/// The longest one fetch may take, from connect to the end of the body.
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);

/// A card ready to price with.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct LoadedRateCard {
    /// The parsed card.
    pub card: RateCard,
    /// How long ago it was fetched.
    pub age: Duration,
    /// Whether it is older than [`RATE_CARD_MAX_AGE`] and served anyway.
    pub stale: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct CacheFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fetched_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    card: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failure: Option<Failure>,
}

#[derive(Serialize, Deserialize)]
struct Failure {
    at: u64,
    reason: UnavailableReason,
    cause: String,
}

/// The card a cache file holds, when this build reads it.
struct Held {
    loaded: LoadedRateCard,
    fetched_at: u64,
    raw: Value,
    etag: Option<String>,
}

/// A card as of now: downloaded, or held and confirmed unchanged.
struct Fresh {
    card: RateCard,
    raw: Value,
    etag: Option<String>,
}

/// Returns the rate card at `url`, keeping it in `cache_path`.
///
/// A card fetched from `url` within [`RATE_CARD_MAX_AGE`] serves without a
/// request, and what was cached from another URL is dropped. Otherwise the card is fetched, with no redirect followed, and
/// cached; a card that came with an `ETag` is asked for with it, and a `304
/// Not Modified` renews its age. A fetch that fails leaves an older cached card serving as stale,
/// and no load sends a request for an hour after it. `url` of `None` turns
/// fetching off. A cache that cannot be written is a warning on
/// [`PRICING_TARGET`], and the fetched card still serves.
///
/// # Errors
///
/// Returns why there is no card: fetching is off, the fetch failed, or the
/// answer is not a card this build reads.
pub async fn load_rate_card(
    url: Option<&str>,
    cache_path: &Path,
    user_agent: &str,
) -> Result<LoadedRateCard, RateCardUnavailable> {
    let Some(url) = url else {
        return Err(RateCardUnavailable {
            reason: UnavailableReason::FetchingOff,
            message: "fetching the rate card is turned off".to_string(),
        });
    };
    let now = epoch_secs();
    let mut cache = read_cache(cache_path);
    if cache.url.as_deref() != Some(url) {
        cache = CacheFile::default();
    }
    let held = held_card(&cache, now);
    if let Some(held) = &held
        && !held.loaded.stale
    {
        return Ok(held.loaded.clone());
    }
    if let Some(failure) = &cache.failure
        && Duration::from_secs(now.abs_diff(failure.at)) < FETCH_HOLD
    {
        return held
            .map(|held| held.loaded)
            .ok_or_else(|| RateCardUnavailable {
                reason: failure.reason,
                message: failure.cause.clone(),
            });
    }
    match fetch(url, user_agent, held.as_ref()).await {
        Ok(Fresh { card, raw, etag }) => {
            write_cache(
                cache_path,
                &CacheFile {
                    url: Some(url.to_string()),
                    fetched_at: Some(now),
                    card: Some(raw),
                    etag,
                    failure: None,
                },
            );
            Ok(LoadedRateCard {
                card,
                age: Duration::ZERO,
                stale: false,
            })
        }
        Err(unavailable) => {
            write_cache(
                cache_path,
                &CacheFile {
                    url: Some(url.to_string()),
                    fetched_at: held.as_ref().map(|held| held.fetched_at),
                    card: held.as_ref().map(|held| held.raw.clone()),
                    etag: held.as_ref().and_then(|held| held.etag.clone()),
                    failure: Some(Failure {
                        at: now,
                        reason: unavailable.reason,
                        cause: unavailable.message.clone(),
                    }),
                },
            );
            held.map(|held| held.loaded).ok_or(unavailable)
        }
    }
}

/// The card `cache_path` holds, however old. Sends nothing.
///
/// # Errors
///
/// Returns [`UnavailableReason::NotCached`] when the file holds no card this
/// build reads.
pub fn cached_rate_card(cache_path: &Path) -> Result<LoadedRateCard, RateCardUnavailable> {
    held_card(&read_cache(cache_path), epoch_secs())
        .map(|held| held.loaded)
        .ok_or_else(|| RateCardUnavailable {
            reason: UnavailableReason::NotCached,
            message: format!("no rate card is cached at {}", cache_path.display()),
        })
}

fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// The cache file's contents; a file that is missing or does not parse holds
/// nothing.
fn read_cache(cache_path: &Path) -> CacheFile {
    std::fs::read(cache_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn held_card(cache: &CacheFile, now: u64) -> Option<Held> {
    let raw = cache.card.clone()?;
    let fetched_at = cache.fetched_at?;
    let card = RateCard::parse(raw.to_string().as_bytes()).ok()?;
    let age = Duration::from_secs(now.abs_diff(fetched_at));
    Some(Held {
        loaded: LoadedRateCard {
            card,
            age,
            stale: age >= RATE_CARD_MAX_AGE,
        },
        fetched_at,
        raw,
        // A value no header can carry would fail every fetch before it is sent.
        etag: cache
            .etag
            .clone()
            .filter(|tag| reqwest::header::HeaderValue::from_str(tag).is_ok()),
    })
}

fn write_cache(cache_path: &Path, file: &CacheFile) {
    let written = serde_json::to_vec(file)
        .map_err(std::io::Error::other)
        .and_then(|bytes| {
            if let Some(dir) = cache_path.parent() {
                create_store_dir(dir)?;
            }
            write_atomically(cache_path, &bytes)
        });
    if let Err(error) = written {
        tracing::warn!(
            target: PRICING_TARGET,
            "could not write the rate card cache {}: {error}",
            cache_path.display()
        );
    }
}

fn fetch_failed(cause: impl Into<String>) -> RateCardUnavailable {
    RateCardUnavailable {
        reason: UnavailableReason::FetchFailed,
        message: cause.into(),
    }
}

/// The cause chain of a transport error without the URL, which may hold a
/// credential.
fn unsent(error: reqwest::Error) -> RateCardUnavailable {
    let unusable = error.is_builder();
    let cause = cause_chain(&error.without_url());
    if unusable {
        fetch_failed(format!("the rate card URL cannot be requested: {cause}"))
    } else {
        fetch_failed(cause)
    }
}

/// Fetches the card at `url`, asking whether `held` is still the card when it
/// came with an `ETag`.
async fn fetch(
    url: &str,
    user_agent: &str,
    held: Option<&Held>,
) -> Result<Fresh, RateCardUnavailable> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(FETCH_TIMEOUT)
        .build()
        .map_err(unsent)?;
    let mut request = client
        .get(url)
        .header(reqwest::header::USER_AGENT, user_agent);
    let revalidating = held.and_then(|held| Some((held.etag.as_deref()?, held)));
    if let Some((etag, _)) = revalidating {
        request = request.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    let mut response = request.send().await.map_err(unsent)?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_MODIFIED
        && let Some((etag, held)) = revalidating
    {
        return Ok(Fresh {
            card: held.loaded.card.clone(),
            raw: held.raw.clone(),
            etag: Some(etag.to_string()),
        });
    }
    if !status.is_success() {
        let unfollowed = if status.is_redirection() {
            ", and redirects are not followed"
        } else {
            ""
        };
        return Err(fetch_failed(format!(
            "the rate card URL answered HTTP {}{unfollowed}",
            status.as_u16()
        )));
    }
    // A value that is not visible ASCII cannot be sent back.
    let etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unsent)? {
        if body.len() + chunk.len() > RATE_CARD_MAX_BYTES {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    let card = RateCard::parse(&body)?;
    let raw = serde_json::from_slice(&body).map_err(|e| fetch_failed(e.to_string()))?;
    Ok(Fresh { card, raw, etag })
}
