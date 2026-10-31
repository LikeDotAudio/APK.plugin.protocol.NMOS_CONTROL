// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apkaudio-nmos-control` — the NMOS **controller** half: IS-04 Query and IS-05
//! Connection, over HTTP.
//!
//! # Why this is a separate crate from `apkaudio-nmos`
//!
//! That one is discovery-only and says so in its own header, which is a contract
//! rather than a note. It finds registries and nodes over mDNS and calls nothing.
//! This one calls things. Keeping them apart is the whole of PLAN-319.01 step 1:
//! four documents described APK.audio as a working NMOS controller while the only
//! NMOS crate in the repository had no HTTP client in its `Cargo.toml` at all.
//!
//! # The one rule that matters more than the rest
//!
//! **A Query API response is a PAGE, and a clean 200 is not the whole answer.**
//! Measured against this bench's registry on 2026-09-05: `GET /senders` returned
//! 200 with **10** entries; there were **55**. Same for receivers and flows, and
//! sources returned 10 of 56. Nothing in the body says so — the page size is
//! announced only in `X-Paging-Limit`, and the rest is reachable only by
//! following `Link: …; rel="next"`. A controller that reads the body and stops
//! reports a confidently wrong number, and every count it publishes is wrong by
//! the same silent factor. `list()` follows the links; there is deliberately no
//! single-page entry point on this type for callers to reach for by mistake.
//!
//! # Scope, stated the way the sibling crate states its own
//!
//! IS-04 Query (read), IS-05 Connection (stage, activate, read back) and the
//! IS-04 Query **WebSocket subscription** are here — the last of them landed as
//! PLAN-319.01 step 4, which is where a controller stops being a script.
//!
//! The AMWA testing FACADE is here too, as `facade.rs` — `IS-04-04` does not
//! read an API and grade the answers the way `IS-04-01` grades a node. It
//! stands up its own mock registry and mock node and DRIVES a controller under
//! test, reaching it through a facade that asks questions in prose and expects
//! the controller to perform them. That is the surface this crate is graded
//! through, and it is what `subscriber` was waiting on.
//!
//! # The number, and the one test that did not run
//!
//! `IS-04-04` against this crate, three consecutive runs on 2026-09-07:
//! **test_02, test_03, test_04 and test_05 all Pass; test_01 Disabled.** Every
//! answer was computed from a live Query API read — see `facade.rs` on why it
//! must be, and on what it declines rather than guess.
//!
//! **test_01 is the one that did not run.** It grades whether the controller
//! finds the registry by unicast DNS-SD, and `conf/UserConfig.py` on this bench
//! turns DNS-SD off — for a stated reason, that the suite would otherwise grade
//! a registry it created itself. The walk itself is the sibling
//! `apkaudio_nmos::unicast` (discovery stays in the discovery crate), and this
//! crate is its caller since LOOSE-nmos-unicast:
//! `registry_agent::discover_query_base` is the fallback both `query_base` and
//! the facade's `LiveNcut` use when nobody named a registry
//! (`APK_NMOS_DNS_SERVER` + `APK_NMOS_DNS_DOMAIN` point it at the suite's DNS
//! server). test_01 stays ungraded until a suite run with DNS-SD on, so
//! `controller` still carries that asterisk.

pub mod connection;
pub mod device_records;
pub mod facade;
pub mod query;
pub mod registry_agent;
pub mod subscription;

pub use registry_agent::run_registry_agent;

/// Implementation state. Read paths, connection management, the Query
/// WebSocket subscription and the AMWA testing facade are all real, and
/// `IS-04-04` has now graded them — four of its five tests Pass and the fifth
/// (unicast DNS-SD, wired since LOOSE-nmos-unicast) has not been run.
/// Deliberately still not the word "complete" — the same discipline
/// `apkaudio-nmos::STATUS` keeps. PLAN-319.01.
pub const STATUS: &str = "controller";

/// Everything that can go wrong reaching an NMOS API, as one type.
///
/// `Status` carries the code AND the body: an IS-05 activation refused with 423
/// Locked and one refused with 400 Bad Request need different handling, and the
/// body is where a registry says which parameter it disliked.
#[derive(Debug)]
pub enum NmosError {
    /// The request never completed — connection refused, DNS, timeout.
    Transport(String),
    /// The API answered, and not with a 2xx.
    Status { code: u16, body: String },
    /// The API answered 2xx with something that is not the JSON we expected.
    Malformed(String),
}

impl std::fmt::Display for NmosError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NmosError::Transport(why) => write!(f, "transport: {why}"),
            NmosError::Status { code, body } => write!(f, "HTTP {code}: {body}"),
            NmosError::Malformed(why) => write!(f, "malformed response: {why}"),
        }
    }
}

impl std::error::Error for NmosError {}

/// One HTTP GET returning `(body, headers we care about)`.
///
/// Split out because both API clients need the same error mapping, and because
/// `ureq` reports a non-2xx as an `Err` rather than an `Ok` with a code — which
/// is easy to get wrong once and then wrong everywhere.
pub(crate) fn get(agent: &ureq::Agent, url: &str) -> Result<ureq::Response, NmosError> {
    match agent.get(url).call() {
        Ok(response) => Ok(response),
        Err(ureq::Error::Status(code, response)) => Err(NmosError::Status {
            code,
            body: response.into_string().unwrap_or_default(),
        }),
        Err(other) => Err(NmosError::Transport(other.to_string())),
    }
}

/// This crate's own self test — what it can prove about itself with nothing
/// plugged in. Reached from the bus through `outgoing/selftest_run`; see
/// `apkaudio_contracts::self_test` for the two inputs and the withdrawal the
/// first of them performs. PLAN-459.01.
pub mod self_test;
