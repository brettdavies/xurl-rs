//! The billable units of the requests a client has sent.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value;

use crate::api::request::RequestTarget;

use super::card::RateUnit;
use super::links::holds_link;
use super::quote::quote_units;
use super::rows::{
    Bills, INCLUDED_MEDIA, INCLUDED_PLACES, INCLUDED_POLLS, INCLUDED_POSTS, INCLUDED_USERS,
    includes_take_owned_rate, post_row,
};
use super::target::Target;

/// What one request bills, before any price is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RequestUnits {
    /// The request's method, upper case.
    pub method: String,
    /// The spec's path template, or the request's path without its query
    /// when no one template fits it.
    pub endpoint: String,
    /// One line per pricing row the request bills, none when it bills
    /// nothing, as a request X answered outside 2xx does; `None` when no row
    /// prices the endpoint.
    pub lines: Option<Vec<UnitLine>>,
    /// Set for a read of the signed-in account's own `{id}` whose account is
    /// not the recorded owner of its app's developer app.
    pub unconfirmed_owner: Option<UnconfirmedOwner>,
}

/// An account whose own data was read while it is not the recorded owner of
/// the developer app, so its resources take the normal rate.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnconfirmedOwner {
    /// What the record lacks.
    pub reason: UnconfirmedReason,
    /// The app whose stored credential the request went out under; `None`
    /// for a client built from credentials.
    pub app: Option<String>,
    /// The id of the account whose data was read.
    pub account_id: String,
    /// The account's username as the store holds it.
    pub account_username: Option<String>,
    /// Whether a `GET /2/users/me` naming no scheme or login goes out for
    /// this account, as the store has it.
    pub me_resolves: bool,
}

/// Why an account is not confirmed as the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnconfirmedReason {
    /// No record names an owner of the developer app.
    OwnerUnknown,
    /// The record names another account, or says this one answered that it
    /// does not own the app.
    NotOwner,
}

impl UnconfirmedReason {
    /// The stable kebab-case word `xr`'s `cost` object carries.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OwnerUnknown => "owner-unknown",
            Self::NotOwner => "not-owner",
        }
    }
}

/// Whose data a request read, as far as the price turns on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OwnData {
    /// Not the signed-in account's own, or a credential that stores no
    /// account.
    No,
    /// The signed-in account's own, and that account owns the developer app.
    Owned,
    /// The signed-in account's own, and its ownership is not confirmed.
    Unconfirmed(UnconfirmedOwner),
}

impl OwnData {
    pub(super) const fn is_owned(&self) -> bool {
        matches!(self, Self::Owned)
    }

    /// Whether what `endpoint`'s answer includes takes the owned rate, as its
    /// data does.
    pub(super) fn covers_includes(&self, endpoint: &str) -> bool {
        self.is_owned() && includes_take_owned_rate(endpoint)
    }

    pub(super) fn unconfirmed(self) -> Option<UnconfirmedOwner> {
        match self {
            Self::Unconfirmed(owner) => Some(owner),
            Self::No | Self::Owned => None,
        }
    }
}

/// The units one request bills under one pricing row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnitLine {
    /// The row, spelled as X's pricing page spells it.
    pub row: &'static str,
    /// Whether the row prices a resource or a request.
    pub unit: RateUnit,
    /// How many of that unit.
    pub count: u64,
    /// Whether these take the Owned Reads price when the rate card lists the
    /// endpoint: the signed-in user's own resources, read under their
    /// `/2/users/{id}/` while they own the developer app, and on a few of
    /// those reads what the answer includes.
    pub own_data: bool,
}

/// The units of the requests sent through a [`crate::api::Client`], in the
/// order they were answered.
///
/// A client records only into a log it was handed, and clones share one log,
/// so clients handed one handle record together. It holds every request until
/// [`Self::take`] drains it.
#[derive(Debug, Clone, Default)]
pub struct RequestLog(Arc<Mutex<Entries>>);

#[derive(Debug, Default)]
struct Entries {
    requests: Vec<RequestUnits>,
    /// The resources already counted since the last drain, each under its
    /// row: X bills a resource once a day, however often it comes back, and a
    /// post and a user can share an id.
    counted: HashSet<(&'static str, String)>,
}

/// Each array of a response's `includes`, with the row its items take and the
/// key that names one. Raw answers keep X's `tweets`; typed ones are read as
/// `posts`.
const INCLUDES: [(&str, &str, &str); 6] = [
    ("users", INCLUDED_USERS, "id"),
    ("posts", INCLUDED_POSTS, "id"),
    ("tweets", INCLUDED_POSTS, "id"),
    ("media", INCLUDED_MEDIA, "media_key"),
    ("polls", INCLUDED_POLLS, "id"),
    ("places", INCLUDED_PLACES, "id"),
];

/// What X answered a request with.
pub(crate) struct Answer<'a> {
    /// Whether the status was 2xx.
    pub(crate) succeeded: bool,
    /// The body, when it could be read.
    pub(crate) body: Option<&'a Value>,
}

impl RequestLog {
    /// An empty log.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Drains the requests recorded since the last call. A resource is counted
    /// once between two calls.
    #[must_use]
    pub fn take(&self) -> Vec<RequestUnits> {
        let mut entries = self.lock();
        entries.counted.clear();
        std::mem::take(&mut entries.requests)
    }

    /// Records one answered request. `sent` is the body that went out, and
    /// `own_data` whose data the request read.
    pub(super) fn record(
        &self,
        method: &str,
        target: Target,
        sent: &str,
        own_data: OwnData,
        answer: &Answer<'_>,
    ) {
        let mut entries = self.lock();
        // X answered a read and its body never arrived, so the run is billed
        // for the most the request could have returned.
        let lost = answer.succeeded && answer.body.is_none();
        if lost && matches!(target.bills, Bills::Lookup(_) | Bills::List(_)) {
            let quoted = quote_units(method, target, sent, own_data);
            entries.requests.push(quoted);
            return;
        }
        let lines = match target.bills {
            _ if !answer.succeeded => Some(Vec::new()),
            Bills::Nothing => None,
            Bills::Request(row) => Some(vec![one_request(row)]),
            Bills::Post => Some(vec![one_request(post_row_of(sent))]),
            Bills::Lookup(row) | Bills::List(row) => {
                Some(entries.count(row, &target.endpoint, &own_data, answer.body))
            }
        };
        entries.requests.push(RequestUnits {
            method: method.to_string(),
            endpoint: target.endpoint,
            lines,
            unconfirmed_owner: own_data.unconfirmed(),
        });
    }

    /// Records a `GET` that the sign-in and refresh paths send with an HTTP
    /// client of their own.
    pub(crate) fn record_lookup(&self, url: &str, base_url: &str, answer: &Answer<'_>) {
        let target = Target::of("GET", &RequestTarget::RawUrl(url.to_string()), base_url);
        self.record("GET", target, "", OwnData::No, answer);
    }

    fn lock(&self) -> MutexGuard<'_, Entries> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Entries {
    /// The lines a read's answer bills: its `data` under `row`, and what it
    /// included under each of theirs.
    fn count(
        &mut self,
        row: &'static str,
        endpoint: &str,
        own_data: &OwnData,
        body: Option<&Value>,
    ) -> Vec<UnitLine> {
        let mut lines = Vec::new();
        let Some(body) = body else {
            return lines;
        };
        let data = self.unseen(row, "id", body.get("data"));
        add_resources(&mut lines, row, data, own_data.is_owned());
        let owned = own_data.covers_includes(endpoint);
        for (name, under, key) in INCLUDES {
            let resources = body.get("includes").and_then(|all| all.get(name));
            add_resources(&mut lines, under, self.unseen(under, key, resources), owned);
        }
        lines
    }

    /// How many of `resources`, one or an array of them, are new under `row`,
    /// telling them apart by their `key`.
    fn unseen(&mut self, row: &'static str, key: &str, resources: Option<&Value>) -> u64 {
        let items: &[Value] = match resources {
            Some(Value::Array(items)) => items,
            Some(item @ Value::Object(_)) => std::slice::from_ref(item),
            _ => return 0,
        };
        let new = items
            .iter()
            .filter(|item| match item.get(key).and_then(Value::as_str) {
                Some(id) => self.counted.insert((row, id.to_string())),
                None => true,
            })
            .count();
        new as u64
    }
}

pub(super) fn one_request(row: &'static str) -> UnitLine {
    UnitLine {
        row,
        unit: RateUnit::Request,
        count: 1,
        own_data: false,
    }
}

/// Adds `count` resources to the line for `row`, leaving out a row that
/// bills none.
pub(super) fn add_resources(
    lines: &mut Vec<UnitLine>,
    row: &'static str,
    count: u64,
    own_data: bool,
) {
    if count == 0 {
        return;
    }
    let same = lines
        .iter_mut()
        .find(|line| line.row == row && line.own_data == own_data);
    match same {
        Some(line) => line.count = line.count.saturating_add(count),
        None => lines.push(UnitLine {
            row,
            unit: RateUnit::Resource,
            count,
            own_data,
        }),
    }
}

/// The row the post in `body` takes.
pub(super) fn post_row_of(body: &str) -> &'static str {
    let post: Value = serde_json::from_str(body).unwrap_or_default();
    let text = post.get("text").and_then(Value::as_str).unwrap_or_default();
    post_row(holds_link(text), post.get("reply").is_some())
}
