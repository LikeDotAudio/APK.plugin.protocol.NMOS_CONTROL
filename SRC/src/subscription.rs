// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! IS-04 Query **WebSocket** subscription — the point where a controller stops
//! being a script.
//!
//! `query.rs` asks the registry what it holds. This asks the registry to *tell
//! us when it changes*, which is a different relationship and the one AMWA
//! `IS-04-04` grades: a controller that polls sees a receiver appear on its next
//! sweep, and a controller that subscribes sees it appear.
//!
//! # Three things about IS-04 subscriptions that read as bugs if you do not know
//!
//! **1. `POST /subscriptions` answers 200, not 201, the second time.** The
//! registry deduplicates by the subscription's parameters, so an identical
//! request returns the EXISTING subscription with a 200. A client that accepts
//! only 201 works once and then fails forever, on a restart, against a registry
//! doing exactly what the spec tells it to. Both codes are success here.
//!
//! **2. The first grain is the whole world, and NOTHING IN IT SAYS SO.** On
//! connect the registry sends a grain carrying the current state of every
//! matching resource. Measured against this bench's registry on 2026-09-05,
//! subscribing to `/nodes` (four nodes, quiet): the first grain carries four
//! items, each with **both** `pre` and `post`, `origin_timestamp` equal to
//! `sync_timestamp` — and then nothing, ever. An ordinary change grain from the
//! same registry is identical in every one of those respects. There is no field
//! that distinguishes them.
//!
//! So `is_sync` is **positional**: the first batch off a fresh socket begins the
//! state, and it is set by `EventStream` rather than by `parse_grain` — which
//! cannot know, and says so instead of guessing. A first attempt here read it
//! off the timestamps. It classified *every* grain as a sync, and its unit test
//! passed, because the fixture had been written from the same wrong belief.
//!
//! **And `is_sync` marks where the state STARTS, not where it ends.** Measured
//! on `/senders`, 203 of them: the state arrived as **21 grains** of ten and
//! three, indistinguishable from churn, with nothing marking the last one. So a
//! controller cannot bracket the state either — which is why the answer below
//! matters more than this flag does.
//!
//! **2b. Most grains say nothing changed, and they are shaped like changes.**
//! Every item in every grain measured on this bench had `pre` **equal to**
//! `post` — a re-registration on heartbeat restates a resource identically, and
//! the registry forwards it. A controller that re-routes on `Modified` re-routes
//! its whole registry every heartbeat. That is why `Change` has a fourth
//! variant, `Restated`, rather than a boolean somebody can forget to read: a
//! `match` makes the caller decide.
//!
//! **`Restated` is also the way out of the two problems above.** A restatement
//! is a no-op whether it arrived in the state or in a heartbeat, so a controller
//! that acts on `changes()` is correct without ever needing to know where the
//! state began or ended. The same `/senders` run: 21 grains, 203 items, **203
//! restatements and zero items of news**. `is_sync` is reported because it is
//! knowable and occasionally useful; `changes()` is what to build on.
//!
//! **3. `ws_href` is the registry's idea of its own address.** A registry in a
//! container commonly advertises a hostname that resolves inside the container
//! network and nowhere else. That is not this crate's bug to fix — but it is
//! this crate's job to say so, so `connect_at` exists beside `connect` for a
//! caller that knows better than the registry does.
//!
//! # What this does not do
//!
//! **`wss://` is not reachable.** `tungstenite` is built here without a TLS
//! stack, deliberately (see `Cargo.toml`). A `wss://` href is refused up front
//! with a message saying why, rather than failing deep inside a handshake with a
//! transport error that reads like a network fault.
//!
//! # A quiet registry is the normal case, and a blocking read cannot see it
//!
//! `next_batch` blocks until something arrives, and against `/nodes` on this
//! bench that is **forever**: four nodes, one state grain, then silence. A
//! controller looping on it cannot honour a deadline, answer a shutdown, or do
//! anything else — the first draft of `examples/watch_registry.rs` hung on
//! exactly this and had to be killed. So `next_batch_within` exists, and
//! `Ok(None)` means *the registry had nothing to say in that window*, which is
//! an answer rather than a fault — the same shape as `get_by_id` returning
//! `Ok(None)` for a 404.
//!
//! Must not: report the state grain as a set of changes, or block a caller that
//! gave a deadline.

use crate::query::{QueryClient, API_VERSION};
use crate::NmosError;
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::Duration;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// What to subscribe to.
///
/// `resource_path` is a Query API collection with a leading slash —
/// `/senders`, `/receivers`. `params` is the same RQL/basic filter a `GET`
/// would take, and an empty map means everything.
#[derive(Debug, Clone)]
pub struct SubscriptionSpecification {
    pub resource_path: String,
    pub params: Value,
    /// The floor on how often the registry will send. 100 ms is the figure the
    /// AMWA test suite uses; zero asks for every change, which on a busy
    /// registry is a way to be sent more than can be read.
    pub max_update_rate_ms: u64,
    /// A persistent subscription outlives its socket and must be deleted by
    /// hand. Default false: a controller that crashes should not leave state on
    /// somebody else's registry.
    pub persist: bool,
}

impl SubscriptionSpecification {
    pub fn new(resource_path: impl Into<String>) -> Self {
        Self {
            resource_path: resource_path.into(),
            params: json!({}),
            max_update_rate_ms: 100,
            persist: false,
        }
    }
}

/// A subscription the registry has created and is holding open for us.
#[derive(Debug, Clone)]
pub struct Subscription {
    pub id: String,
    /// Where to connect. See the header: this is the registry's own idea of its
    /// address and is not always reachable from here.
    pub ws_href: String,
    /// True when the registry created this one, false when it handed back an
    /// existing subscription with the same parameters. Carried because "did I
    /// make this?" decides whether tearing it down is polite or destructive.
    pub created: bool,
}

/// What happened to one resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// `post` and no `pre`.
    Added,
    /// Both sides, and they DIFFER. The only one of these that is news.
    Modified,
    /// Both sides, and they are identical — the registry restating what it
    /// already holds, which is what a heartbeat re-registration produces. A
    /// variant rather than a flag on `Modified` because on this bench it is the
    /// COMMON case: every item of every grain measured on 2026-09-05 was one of
    /// these, and a controller that treats them as modifications re-routes its
    /// whole registry on every heartbeat.
    Restated,
    /// `pre` and no `post`.
    Removed,
}

/// One resource's change, out of a grain.
#[derive(Debug, Clone)]
pub struct ResourceEvent {
    /// The resource id. The full Query path is the batch's `topic` + this.
    pub path: String,
    pub change: Change,
    pub pre: Option<Value>,
    pub post: Option<Value>,
}

/// One grain: everything the registry sent in one message.
#[derive(Debug, Clone)]
pub struct Batch {
    /// e.g. `/senders/` — a prefix, with both slashes.
    pub topic: String,
    pub events: Vec<ResourceEvent>,
    /// The first batch off this socket — where the registry's state dump
    /// BEGINS. Set by `EventStream`; a `Batch` from `parse_grain` alone always
    /// reads `false`, because a grain on its own does not carry the answer.
    ///
    /// **It does not bracket the state.** 203 senders arrived here as 21 grains
    /// with nothing marking the last. Build on `changes()` instead — see header
    /// point 2b.
    pub is_sync: bool,
}

impl Batch {
    /// The events that are actually news — everything except `Restated`.
    ///
    /// The one line most callers want, and the one they would otherwise write
    /// wrong: see header point 2b. On this bench it is usually empty.
    pub fn changes(&self) -> impl Iterator<Item = &ResourceEvent> {
        self.events
            .iter()
            .filter(|event| event.change != Change::Restated)
    }
}

impl QueryClient {
    /// Ask the registry to open a subscription.
    ///
    /// 200 and 201 are both success — see header point 1. Anything else is an
    /// error carrying the registry's own body, because a 400 here names the
    /// parameter it disliked and that is the only useful thing about it.
    pub fn subscribe(&self, spec: &SubscriptionSpecification) -> Result<Subscription, NmosError> {
        let url = format!("{}/x-nmos/query/{}/subscriptions", self.base(), API_VERSION);
        let body = json!({
            "max_update_rate_ms": spec.max_update_rate_ms,
            "resource_path": spec.resource_path,
            "params": spec.params,
            "persist": spec.persist,
            // The registry decides the scheme of the href it hands back from
            // this, so it is stated rather than defaulted: asking for a secure
            // subscription from a client with no TLS stack would produce a
            // `wss://` we then refuse, which is a confusing way to fail.
            "secure": false,
        });

        let response = match self.agent().post(&url).send_json(body) {
            Ok(response) => response,
            Err(ureq::Error::Status(code, response)) => {
                return Err(NmosError::Status {
                    code,
                    body: response.into_string().unwrap_or_default(),
                })
            }
            Err(other) => return Err(NmosError::Transport(other.to_string())),
        };

        let created = response.status() == 201;
        let text = response
            .into_string()
            .map_err(|e| NmosError::Transport(e.to_string()))?;
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| NmosError::Malformed(format!("subscriptions: {e}")))?;

        let id = parsed
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| NmosError::Malformed("subscription has no id".into()))?
            .to_string();
        let ws_href = parsed
            .get("ws_href")
            .and_then(Value::as_str)
            .ok_or_else(|| NmosError::Malformed("subscription has no ws_href".into()))?
            .to_string();

        Ok(Subscription { id, ws_href, created })
    }

    /// Delete a subscription we created.
    ///
    /// **A non-persistent subscription cannot be deleted, and that is not an
    /// error.** Measured on this bench: `DELETE` on one answers *403 Forbidden;
    /// a non-persistent subscription is managed by the Query API and cannot be
    /// deleted*. The registry reaps it when the socket closes, which is the
    /// correct teardown and is what `EventStream::close` does. So 403 and 404
    /// are both `Ok`: the thing we wanted gone is gone, or was never ours to
    /// remove. Only `persist: true` subscriptions are this function's real work,
    /// and those are the ones that leak if nobody calls it.
    pub fn unsubscribe(&self, id: &str) -> Result<(), NmosError> {
        let url = format!(
            "{}/x-nmos/query/{}/subscriptions/{}",
            self.base(),
            API_VERSION,
            id
        );
        match self.agent().delete(&url).call() {
            Ok(_) => Ok(()),
            Err(ureq::Error::Status(403, _)) | Err(ureq::Error::Status(404, _)) => Ok(()),
            Err(ureq::Error::Status(code, response)) => Err(NmosError::Status {
                code,
                body: response.into_string().unwrap_or_default(),
            }),
            Err(other) => Err(NmosError::Transport(other.to_string())),
        }
    }
}

/// A connected subscription, read one grain at a time.
pub struct EventStream {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    /// Whether the state grain has been handed out yet. This is the whole of
    /// `is_sync` — see header point 2. It lives here because the socket is the
    /// only thing that knows which message was first.
    synced: bool,
}

impl EventStream {
    /// Connect to the `ws_href` the registry gave us.
    pub fn connect(subscription: &Subscription) -> Result<Self, NmosError> {
        Self::connect_at(&subscription.ws_href)
    }

    /// How long a read may block before it gives up and reports nothing.
    ///
    /// `None` restores blocking forever, which is right for a thread that has
    /// nothing else to do and wrong for everything else. Applied to the socket
    /// rather than tracked here, so it bounds the actual syscall.
    pub fn set_read_timeout(&mut self, timeout: Option<Duration>) -> Result<(), NmosError> {
        let stream = match self.socket.get_ref() {
            MaybeTlsStream::Plain(stream) => stream,
            // Unreachable while this crate is built without a TLS stack, and a
            // named error rather than a panic for the day somebody adds one.
            _ => {
                return Err(NmosError::Transport(
                    "read timeout on a TLS stream is not implemented".into(),
                ))
            }
        };
        stream
            .set_read_timeout(timeout)
            .map_err(|e| NmosError::Transport(e.to_string()))
    }

    /// Connect to an address the CALLER chose. See header point 3: a registry
    /// in a container advertises a hostname that resolves inside the container
    /// network, and the caller is often the only one who knows the real route.
    pub fn connect_at(href: &str) -> Result<Self, NmosError> {
        if href.starts_with("wss://") {
            return Err(NmosError::Transport(format!(
                "{href} is wss:// and this crate is built without a TLS stack. \
                 Add a tungstenite TLS feature in Cargo.toml, or subscribe over \
                 ws://. Refused here rather than in the handshake, where it \
                 reads as a network fault."
            )));
        }
        let (socket, _response) = tungstenite::connect(href)
            .map_err(|e| NmosError::Transport(format!("{href}: {e}")))?;
        Ok(Self { socket, synced: false })
    }

    /// Wait up to `timeout` for a grain. `Ok(None)` means the registry had
    /// nothing to say in that window.
    ///
    /// **Silence is the normal state of a healthy registry**, not a fault — see
    /// the header. A caller with a deadline, a shutdown flag, or anything else
    /// to do reaches for this rather than `next_batch`.
    pub fn next_batch_within(&mut self, timeout: Duration) -> Result<Option<Batch>, NmosError> {
        self.set_read_timeout(Some(timeout))?;
        let result = self.read_text();
        // Restore blocking, so the timeout is a property of THIS call rather
        // than a mode the stream is silently left in.
        let restored = self.set_read_timeout(None);
        match result {
            Ok(text) => {
                restored?;
                self.finish(&text).map(Some)
            }
            // NOT a string match on the message. Linux reports a socket read
            // timeout as EAGAIN, whose Display is "Resource temporarily
            // unavailable" -- nothing like `ErrorKind::WouldBlock`'s own
            // "operation would block", which is what a string match would look
            // for. A first version did exactly that and reported every quiet
            // second as a transport fault. Both kinds, because the platforms
            // disagree: Linux gives WouldBlock, Windows gives TimedOut.
            Err(tungstenite::Error::Io(io))
                if matches!(io.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                restored?;
                Ok(None)
            }
            Err(other) => Err(transport(other)),
        }
    }

    /// Block until the registry sends a grain, and return what changed.
    pub fn next_batch(&mut self) -> Result<Batch, NmosError> {
        let text = self.read_text().map_err(transport)?;
        self.finish(&text)
    }

    /// One text payload off the socket, with pings answered and keepalives
    /// swallowed.
    ///
    /// A caller looping on this wants resources, and a keepalive delivered as an
    /// empty batch would be indistinguishable from a registry saying "nothing
    /// changed", which it never says. The error type is `tungstenite`'s own and
    /// not `NmosError`, so `next_batch_within` can still see the io kind — the
    /// whole reason this is a separate function.
    fn read_text(&mut self) -> Result<String, tungstenite::Error> {
        loop {
            match self.socket.read()? {
                Message::Text(text) => return Ok(text.to_string()),
                Message::Binary(bytes) => {
                    return Ok(String::from_utf8_lossy(&bytes).into_owned())
                }
                Message::Ping(payload) => self.socket.send(Message::Pong(payload))?,
                Message::Pong(_) | Message::Frame(_) => continue,
                Message::Close(_) => {
                    return Err(tungstenite::Error::ConnectionClosed);
                }
            }
        }
    }

    /// Parse a payload and stamp `is_sync` from this socket's own history.
    fn finish(&mut self, text: &str) -> Result<Batch, NmosError> {
        let mut batch = parse_grain(text)?;
        // POSITIONAL, and it has to be: nothing in the message says which one
        // this is. Header point 2.
        batch.is_sync = !self.synced;
        self.synced = true;
        Ok(batch)
    }

    /// Close politely. A registry that is told holds no half-open socket.
    pub fn close(mut self) {
        let _ = self.socket.close(None);
    }
}

/// `tungstenite`'s error as this crate's, with the closed socket named.
///
/// A registry that closes the subscription is a normal end and deserves the
/// sentence rather than `ConnectionClosed`, which reads like a client bug.
fn transport(error: tungstenite::Error) -> NmosError {
    match error {
        tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed => {
            NmosError::Transport("the registry closed the subscription".into())
        }
        other => NmosError::Transport(other.to_string()),
    }
}

/// One grain message into a `Batch`, with `is_sync` left `false`.
///
/// Split out from the socket so it can be tested against recorded grains rather
/// than a live registry: a test that needs a running rig is a test that passes
/// silently when the rig is down, which is worse than no test.
pub fn parse_grain(text: &str) -> Result<Batch, NmosError> {
    let parsed: Value = serde_json::from_str(text)
        .map_err(|e| NmosError::Malformed(format!("grain: {e}")))?;

    let grain = parsed
        .get("grain")
        .ok_or_else(|| NmosError::Malformed("message carries no `grain`".into()))?;
    let topic = grain
        .get("topic")
        .and_then(Value::as_str)
        .ok_or_else(|| NmosError::Malformed("grain has no `topic`".into()))?
        .to_string();

    let data = grain
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| NmosError::Malformed("grain has no `data` array".into()))?;

    let mut events = Vec::with_capacity(data.len());
    for item in data {
        let path = item
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| NmosError::Malformed("grain item has no `path`".into()))?
            .to_string();
        // `null` and absent both mean "not present" here: the registry omits the
        // key, but a JSON layer in between may well have filled it in. Treating
        // an explicit null as a value would turn every removal into a
        // modification, silently.
        let pre = item.get("pre").filter(|v| !v.is_null()).cloned();
        let post = item.get("post").filter(|v| !v.is_null()).cloned();
        let change = match (&pre, &post) {
            (None, Some(_)) => Change::Added,
            // Equal sides are a RESTATEMENT, not a modification. See header
            // point 2b: on this bench every item of every grain was one.
            (Some(before), Some(after)) if before == after => Change::Restated,
            (Some(_), Some(_)) => Change::Modified,
            (Some(_), None) => Change::Removed,
            (None, None) => {
                return Err(NmosError::Malformed(format!(
                    "grain item {path} has neither `pre` nor `post` — it says nothing happened"
                )))
            }
        };
        events.push(ResourceEvent { path, change, pre, post });
    }

    // `is_sync` is FALSE here and is not a judgement -- a grain on its own does
    // not carry the answer, and `EventStream` sets it from the socket's own
    // history. Guessing it from the content is what the first version of this
    // module did, and it was wrong on every grain this registry sends.
    Ok(Batch { topic, events, is_sync: false })
}

#[cfg(test)]
#[path = "subscription_tests.rs"]
mod tests;
