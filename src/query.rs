// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! IS-04 Query API — reading the registry, all of it.
//!
//! Read-only by construction: nothing here routes anything, so getting it wrong
//! costs a wrong answer rather than a wrong patch. That is why PLAN-319.01 asks
//! for it first.
//!
//! Must not: return a single page as though it were a collection. See `list`.

use crate::{get, NmosError};
use serde_json::Value;

/// The IS-04 version this client speaks. v1.3 is what the bench registry serves
/// and what the AMWA IS-04-04 controller suite grades against.
pub const API_VERSION: &str = "v1.3";

/// The resource collections a Query API exposes, in the order a controller
/// normally walks them: a receiver is on a device, a device is on a node.
pub const RESOURCES: [&str; 6] = ["nodes", "devices", "sources", "flows", "senders", "receivers"];

/// A Query API at a known base URL.
pub struct QueryClient {
    /// e.g. `http://127.0.0.1:3211` — scheme and authority, no trailing slash.
    base: String,
    agent: ureq::Agent,
    /// What to ask each page for. Settable ONLY so the walk can be proved: with
    /// a large limit a small registry answers in one page and a `list()` that
    /// never followed a link would pass every test. `page_size(1)` against a
    /// real registry is the assertion that the loop works.
    page_size: usize,
}

/// What one paged read actually did, so a caller can prove it did not stop early.
///
/// The count alone cannot distinguish "55 senders" from "10 senders and a
/// pagination bug", which is the whole failure this module is written against —
/// so the number of pages walked is returned rather than logged and dropped.
#[derive(Debug)]
pub struct Page {
    pub items: Vec<Value>,
    pub pages: usize,
    /// The registry's own page size from `X-Paging-Limit`, when it sent one.
    pub server_limit: Option<usize>,
}

impl QueryClient {
    pub fn new(base: impl Into<String>) -> Self {
        Self::with_agent(base, ureq::AgentBuilder::new().build())
    }

    /// The seam the tests use: any `ureq::Agent`, so timeouts and proxies are
    /// the caller's business rather than baked in here.
    pub fn with_agent(base: impl Into<String>, agent: ureq::Agent) -> Self {
        let base = base.into();
        Self { base: base.trim_end_matches('/').to_string(), agent, page_size: 100 }
    }

    /// Ask for `n` per page. See the field: this exists to make the walk
    /// falsifiable, not because a caller should be tuning it.
    pub fn page_size(mut self, n: usize) -> Self {
        self.page_size = n.max(1);
        self
    }

    /// The base URL, for the sibling modules that build their own endpoints on
    /// it. `pub(crate)` rather than public: the base is an implementation
    /// detail of "where this registry is", and a caller who has it can bypass
    /// `list()` -- which is the one thing this type exists to stop.
    pub(crate) fn base(&self) -> &str {
        &self.base
    }

    /// The agent, so `subscription.rs` posts through the same configured client
    /// -- one place for timeouts and proxies rather than two.
    pub(crate) fn agent(&self) -> &ureq::Agent {
        &self.agent
    }

    fn url(&self, resource: &str) -> String {
        format!("{}/x-nmos/query/{}/{}", self.base, API_VERSION, resource)
    }

    /// Every resource of one kind, following `Link: rel="next"` to the end.
    ///
    /// THE PAGE IS NOT THE COLLECTION. This bench's registry answers `/senders`
    /// with 200 and ten of fifty-five, and says so nowhere in the body. The loop
    /// below is the entire reason this crate exists in a controller-shaped form
    /// rather than as four `curl`s.
    ///
    /// `paging.limit` is asked for but never relied on: a registry may cap it
    /// silently, and a client that sets a big limit and reads one page has the
    /// same bug it started with, just harder to see. The links are the authority.
    ///
    /// **THE WALK STARTS AT `paging.since=0:0`, AND THAT IS NOT A DETAIL.** IS-04
    /// pages by update timestamp, and a bare `GET /senders` lands on the NEWEST
    /// page — where `rel="next"` means "updated later than these" and is
    /// therefore empty. Measured here on 2026-09-05: entering without
    /// `paging.since` and following `next` correctly to exhaustion yields **one**
    /// page and 10 of 55 senders. It is the original bug wearing the disguise of
    /// a client that paginates. Entering at the oldest record and walking forward
    /// yields 55 over 7 pages, which is the collection.
    ///
    /// The page cap is a guard against a registry whose `next` link points at
    /// itself — a cycle would otherwise be an infinite loop inside a discovery
    /// thread, which is a hang rather than an error and far worse to diagnose.
    pub fn list(&self, resource: &str) -> Result<Page, NmosError> {
        const MAX_PAGES: usize = 1000;

        let mut url = format!(
            "{}?paging.limit={}&paging.since=0:0",
            self.url(resource),
            self.page_size
        );
        let mut items = Vec::new();
        let mut pages = 0;
        let mut server_limit = None;
        let mut seen = Vec::new();

        loop {
            if seen.contains(&url) {
                return Err(NmosError::Malformed(format!(
                    "pagination cycle: {url} was served twice in one walk"
                )));
            }
            seen.push(url.clone());

            let response = get(&self.agent, &url)?;
            if server_limit.is_none() {
                server_limit = response
                    .header("X-Paging-Limit")
                    .and_then(|v| v.trim().parse().ok());
            }
            let next = response.header("Link").and_then(next_link);
            let body = response
                .into_string()
                .map_err(|e| NmosError::Transport(e.to_string()))?;
            let parsed: Value = serde_json::from_str(&body)
                .map_err(|e| NmosError::Malformed(format!("{resource}: {e}")))?;
            let Value::Array(batch) = parsed else {
                return Err(NmosError::Malformed(format!(
                    "{resource}: expected a JSON array, got {}",
                    kind_of(&parsed)
                )));
            };

            pages += 1;
            let empty = batch.is_empty();
            items.extend(batch);

            // An empty page ends the walk even when a `next` link is offered.
            // A registry paging by timestamp always has a "next" — it means
            // "later than everything you have", not "there is more" — so
            // trusting the link alone walks forever against a quiet registry.
            match next {
                Some(link) if !empty && pages < MAX_PAGES => url = link,
                _ => break,
            }
        }

        Ok(Page { items, pages, server_limit })
    }

    /// One resource by id. `Ok(None)` for a 404, which is an answer rather than
    /// a fault — asking whether a receiver still exists is a normal question.
    pub fn get_by_id(&self, resource: &str, id: &str) -> Result<Option<Value>, NmosError> {
        let url = format!("{}/{}", self.url(resource), id);
        match get(&self.agent, &url) {
            Ok(response) => {
                let body = response
                    .into_string()
                    .map_err(|e| NmosError::Transport(e.to_string()))?;
                serde_json::from_str(&body)
                    .map(Some)
                    .map_err(|e| NmosError::Malformed(format!("{resource}/{id}: {e}")))
            }
            Err(NmosError::Status { code: 404, .. }) => Ok(None),
            Err(other) => Err(other),
        }
    }
}

/// The `rel="next"` URL out of an RFC 5988 `Link` header, if there is one.
///
/// Hand-parsed rather than pulled in as a dependency: the header is a
/// comma-separated list of `<url>; rel="name"`, and a URL may itself contain a
/// comma inside a query string — so the split is on `>` first and the comma
/// second, never the comma alone. That ordering is the whole subtlety.
pub fn next_link(header: &str) -> Option<String> {
    for part in header.split('<').skip(1) {
        let (url, rest) = part.split_once('>')?;
        if rest.split(';').any(|p| {
            // The comma that separates this link from the NEXT one rides along
            // on the last parameter of this one -- `rel="prev",` -- so it is
            // trimmed here. Compared for equality rather than with `contains`,
            // so `rel="nextish"` and `rel="prev next"` are not next links.
            let p = p.trim().trim_end_matches(',').trim();
            p == "rel=\"next\"" || p == "rel=next"
        }) {
            return Some(url.to_string());
        }
    }
    None
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
