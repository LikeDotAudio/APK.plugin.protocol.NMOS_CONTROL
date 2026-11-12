// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The AMWA **Testing Façade** — the surface `IS-04-04` drives this controller through.
//!
//! # Why a controller needs a server at all
//!
//! `IS-04-01` reads a node's API and grades the answers. `IS-04-04` does not:
//! it stands up its own mock registry and mock node and **drives a controller
//! under test**, asking questions in prose — *"select the senders that are
//! registered"* — and grading what the controller does about them. The channel
//! it asks down is the Testing Façade, and until this module existed nothing in
//! this repository could be reached by it. That is PLAN-319.01 step 4.5, and it
//! is why the crate's `STATUS` was `subscriber` rather than a graded word.
//!
//! # The protocol, transcribed rather than guessed
//!
//! Every rule below was read out of the suite image this bench is pinned to —
//! `amwa/nmos-testing@sha256:99a411d…`, the digest in
//! `PODS/POD.protocols/PROTOCOL.discovery.NMOS/Docker/Dockerfile` — and not from prose about it.
//! The plan that asked for this module guessed `GET /x-nmos/controller/questions`
//! plus a `POST …/answer`, and **the direction is the other way round**:
//!
//! * The façade is a **server**. The suite POSTs a question to
//!   `/x-nmos/testquestion/v1.0` on [`FACADE_PORT`] and expects **202** with an
//!   empty body. A missing required field is `400 Missing <field>`.
//!   (`nmos-testing-facade.py::testing_facade_post`.)
//! * The answer does **not** ride that response. It is a second, separate POST,
//!   made by the façade to the `answer_uri` the question carried — which points
//!   at `/x-nmos/testanswer/v1.0` on the suite's own port.
//!   (`nmostesting/TestingFacadeUtils.py::CALLBACK_ENDPOINT`.)
//! * `{"clear": "True"}` is a reset and carries none of the required fields, so
//!   it must be recognised **before** they are checked.
//! * `answer_response` is a **list** of `answer_id` for `multi_choice`, a bare
//!   string for `single_choice`, and `null` for `action`.
//!   (`nmos-testing-facade.py::index`.)
//!
//! # What this module must not do
//!
//! **It must not invent an answer.** Every reply below is derived from a live
//! Query API read through [`crate::query::QueryClient`] — which is the point:
//! the suite is grading whether this controller can see the registry, so an
//! answer computed from the question would grade the façade and not the client.
//! A question it cannot ground returns [`Reply::Decline`] and **nothing is
//! posted back**, which the suite records as a timeout. A timeout is a worse
//! number than a pass and a far better one than a guess.
//!
//! # Where the registry comes from
//!
//! The mock registry is not `nmos-registry:3211`. `ControllerTest` builds a
//! fresh one per run on `PORT_BASE + 100 + 2` and the port is not published by
//! this bench's compose file. Nothing in the question JSON names it — but the
//! **pre-test message's prose does**, in the sentence *"It is possible to reach
//! the Registry via the following URL:"*. [`query_api_url_in`] is the reader for
//! that, and it is the whole of an automated façade's discovery when DNS-SD is
//! off (which `conf/UserConfig.py` sets it to, and says why).

use crate::query::QueryClient;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// The version segment of the façade endpoint. `Config.py` declares
/// `"testing-facade"` with exactly one version and no repo behind it.
pub const FACADE_VERSION: &str = "v1.0";

/// Everything before the version in the endpoint the suite POSTs to.
pub const ENDPOINT_PREFIX: &str = "/x-nmos/testquestion";

/// `CONFIG.TESTING_FACADE_PORT`, restated here because this crate binds it and
/// `conf/UserConfig.py` publishes it — two files that have to agree.
pub const FACADE_PORT: u16 = 5001;

/// The seven fields `testing_facade_post` refuses a question without, in the
/// order it checks them. `timeout` and `metadata` are sent and are **not** in
/// this list, so a question missing either is still a valid question.
pub const REQUIRED_FIELDS: [&str; 7] = [
    "test_type",
    "question_id",
    "name",
    "description",
    "question",
    "answers",
    "answer_uri",
];

/// How the suite wants this question answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestType {
    /// "Click the button." `answer_response` is `null`.
    Action,
    /// Exactly one `answer_id`, as a bare string.
    SingleChoice,
    /// Zero or more `answer_id`s, as a list.
    MultiChoice,
    /// Something this suite version sends and this façade does not know. Kept
    /// rather than rejected: an unknown type is a question to decline, not a
    /// malformed request to 400 — the suite is entitled to grow.
    Unknown(String),
}

impl TestType {
    fn parse(s: &str) -> Self {
        match s {
            "action" => TestType::Action,
            "single_choice" => TestType::SingleChoice,
            "multi_choice" => TestType::MultiChoice,
            other => TestType::Unknown(other.to_string()),
        }
    }
}

/// One offered answer.
///
/// `resource` is optional because an `action` question sends `answers: []` and
/// because the suite is free to offer a choice that is not about a resource.
/// Without it there is nothing to check against the registry, and a candidate
/// with no `resource.id` can only ever be declined.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub answer_id: String,
    pub resource_id: Option<String>,
    pub display: String,
}

/// A question, as this façade needs it.
#[derive(Debug, Clone)]
pub struct Question {
    pub test_type: TestType,
    pub question_id: String,
    pub name: String,
    pub description: String,
    /// The prose shown to a human. It is also the only place the mock
    /// registry's URL appears — see [`query_api_url_in`].
    pub prose: String,
    pub candidates: Vec<Candidate>,
    pub answer_uri: String,
}

/// What arrived on the endpoint.
#[derive(Debug, Clone)]
pub enum Incoming {
    /// `{"clear": "True"}` — the suite finished, or is starting over.
    Clear,
    Ask(Question),
}

/// What this controller says back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// `action` — performed, and `answer_response` is `null`.
    Acted,
    /// `single_choice`.
    One(String),
    /// `multi_choice`. May legitimately be empty.
    Many(Vec<String>),
    /// This façade will not answer, and says why. **Nothing is posted.**
    Decline(String),
}

/// Parse one POST body.
///
/// `Err` is the message that goes back with a 400, and it is worded the way
/// `testing_facade_post` words it — `Missing test_type` — because a suite
/// operator reading a 400 should see the same sentence whichever façade
/// answered it.
pub fn parse_incoming(body: &Value) -> Result<Incoming, String> {
    // BEFORE the field check, not after. A clear carries none of the seven and
    // is not malformed; checking first would 400 every end-of-run reset.
    if body.get("clear").and_then(Value::as_str) == Some("True") {
        return Ok(Incoming::Clear);
    }

    for field in REQUIRED_FIELDS {
        if body.get(field).is_none() {
            return Err(format!("Missing {field}"));
        }
    }

    let text = |k: &str| body[k].as_str().unwrap_or_default().to_string();

    let candidates = body["answers"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|a| Candidate {
                    answer_id: a["answer_id"].as_str().unwrap_or_default().to_string(),
                    resource_id: a
                        .get("resource")
                        .and_then(|r| r.get("id"))
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    display: a["display_answer"].as_str().unwrap_or_default().to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(Incoming::Ask(Question {
        test_type: TestType::parse(&text("test_type")),
        question_id: text("question_id"),
        name: text("name"),
        description: text("description"),
        prose: text("question"),
        candidates,
        answer_uri: text("answer_uri"),
    }))
}

/// The Query API base URL named in a question's prose, if it names one.
///
/// The pre-test message is the only question that carries it, and it carries it
/// as a bare URL on a line of its own — `http://10.0.0.4:5102/x-nmos/query/v1.3`.
/// What is wanted from it is the **authority**, because [`QueryClient`] builds
/// the `/x-nmos/query/<version>/` part itself and would otherwise double it.
///
/// Hand-scanned rather than parsed with a URL crate for the reason the rest of
/// this workspace gives: a repo path beginning `APK:` is a valid URI to every
/// URL parser in this tree, so a parser is a dependency that has already been
/// wrong here once.
pub fn query_api_url_in(prose: &str) -> Option<String> {
    for word in prose.split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_ascii_graphic());
        if !(word.starts_with("http://") || word.starts_with("https://")) {
            continue;
        }
        if !word.contains("/x-nmos/query/") {
            continue;
        }
        let (scheme, rest) = word.split_once("://")?;
        let authority = rest.split('/').next()?;
        if authority.is_empty() {
            continue;
        }
        return Some(format!("{scheme}://{authority}"));
    }
    None
}

/// What to answer, given everything the controller can currently see.
///
/// `visible` is the set of resource ids a live Query API walk returned. It is
/// passed in rather than read here so the rule is a pure function: the whole
/// point of this module is that the answer follows the registry, and a rule
/// that reaches the network cannot be tested against a registry state that no
/// longer exists.
///
/// **`single_choice` answers with the candidate that is NOT visible**, and that
/// is a narrower rule than it looks. `IS-04-04` asks exactly one single-choice
/// question — test_05 part 1, *"select the sender which has been put
/// 'offline'"* — and it offers only senders that **were** registered a moment
/// ago. The answer is therefore the one that has since disappeared. A future
/// single-choice question with the opposite intent would need dispatch on
/// [`Question::name`]; there is deliberately no such dispatch yet, because
/// inventing one for a question nobody has sent is how the first version of
/// `subscription.rs` came to classify every grain as a sync.
pub fn decide(question: &Question, visible: &BTreeSet<String>) -> Reply {
    match &question.test_type {
        TestType::Action => Reply::Acted,

        TestType::MultiChoice => Reply::Many(
            question
                .candidates
                .iter()
                .filter(|c| c.resource_id.as_deref().is_some_and(|id| visible.contains(id)))
                .map(|c| c.answer_id.clone())
                .collect(),
        ),

        TestType::SingleChoice => {
            let gone: Vec<&Candidate> = question
                .candidates
                .iter()
                .filter(|c| c.resource_id.as_deref().is_some_and(|id| !visible.contains(id)))
                .collect();
            match gone.as_slice() {
                [only] => Reply::One(only.answer_id.clone()),
                [] => Reply::Decline(
                    "every offered resource is still in the registry; nothing has gone".into(),
                ),
                many => Reply::Decline(format!(
                    "{} of the offered resources are absent; a single choice cannot say which",
                    many.len()
                )),
            }
        }

        TestType::Unknown(kind) => {
            Reply::Decline(format!("test_type '{kind}' is not one this facade answers"))
        }
    }
}

/// The JSON posted to `answer_uri`, or `None` when the reply is a decline.
///
/// `question_id` is echoed because the suite's integrity check compares it
/// against the question it is waiting on and raises rather than mis-grading.
pub fn answer_body(question: &Question, reply: &Reply) -> Option<Value> {
    let response = match reply {
        Reply::Acted => Value::Null,
        Reply::One(id) => json!(id),
        Reply::Many(ids) => json!(ids),
        Reply::Decline(_) => return None,
    };
    Some(json!({ "question_id": question.question_id, "answer_response": response }))
}

/// The controller behind the façade — what it can see, and where it is looking.
///
/// A trait rather than a concrete client so the answering rule can be exercised
/// without a registry. [`LiveNcut`] is the one that reads a real Query API.
pub trait Ncut: Send + Sync {
    /// Point this controller at a Query API, scheme and authority only.
    /// Called whenever a question's prose names one.
    fn use_registry(&self, base: &str);

    /// Every resource id this controller can see right now, by reading.
    /// `None` means it has no registry to read, which is a decline and not an
    /// empty set — "I looked and there is nothing" and "I could not look" grade
    /// differently.
    fn visible(&self) -> Option<BTreeSet<String>>;
}

/// The real one: a [`QueryClient`] over every collection IS-04 exposes.
///
/// Every collection, not just senders and receivers, because a `resource.id` in
/// a candidate does not say what kind of resource it is — and a controller that
/// guesses the kind in order to look it up has put a second failure mode in
/// front of the first.
pub struct LiveNcut {
    client: Mutex<Option<QueryClient>>,
}

impl Default for LiveNcut {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveNcut {
    pub fn new() -> Self {
        Self { client: Mutex::new(None) }
    }

    /// Start already pointed somewhere — for a bench run where the registry is
    /// known before the first question arrives.
    pub fn at(base: &str) -> Self {
        let this = Self::new();
        this.use_registry(base);
        this
    }
}

impl Ncut for LiveNcut {
    fn use_registry(&self, base: &str) {
        if let Ok(mut slot) = self.client.lock() {
            *slot = Some(QueryClient::new(base));
        }
    }

    fn visible(&self) -> Option<BTreeSet<String>> {
        // NOBODY NAMED A REGISTRY: find one. The pre-test prose (and `at`) win
        // whenever they name one — discovery is the fallback, never the
        // override — but a controller that cannot find a registry on its own
        // is what IS-04-04 test_01 fails. PLAN-975.01.
        let unnamed = self.client.lock().ok().is_some_and(|slot| slot.is_none());
        if unnamed && let Some(base) = crate::registry_agent::discover_query_base() {
            self.use_registry(&base);
        }
        let guard = self.client.lock().ok()?;
        let client = guard.as_ref()?;
        let mut ids = BTreeSet::new();
        for resource in crate::query::RESOURCES {
            // A collection that errors is skipped rather than failing the whole
            // read: a registry mid-write can 500 one endpoint, and answering
            // nothing at all because `/flows` hiccuped would decline a question
            // this controller could have answered off `/senders`.
            match client.list(resource) {
                Ok(page) => ids.extend(
                    page.items
                        .iter()
                        .filter_map(|item| item["id"].as_str())
                        .map(str::to_string),
                ),
                Err(e) => apk_plugin_runner::elog!(warn, "   ⚠️  [facade] {resource}: {e}"),
            }
        }
        Some(ids)
    }
}

/// How long to keep watching for a resource to come back before answering
/// anyway. `IS-04-04` test_05 puts a sender back within 60 seconds and then
/// allows 30 more for the answer; `CONTROLLER_TESTING_TIMEOUT` is 120, so this
/// has to sit inside that or the suite times the question out first.
pub const WATCH_LIMIT: std::time::Duration = std::time::Duration::from_secs(85);

/// How often to look while watching. The registry's own garbage collection runs
/// on 12 seconds and its heartbeat on 5; a second is well inside both, and the
/// suite grades the *latency* between the sender returning and the answer.
pub const WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

/// What this façade remembers between questions.
///
/// **The only thing it remembers is a resource it has itself reported missing**,
/// and that is the whole point. `IS-04-04` test_05 part 2 asks the controller to
/// press the button *as soon as it detects the sender has come back online* —
/// and nothing in the question JSON says that. Only the human-facing prose does.
///
/// Matching on that prose was the obvious answer and it is the wrong one: this
/// crate has already shipped one string-match against an English sentence
/// (`subscription.rs` read a socket timeout off `"Resource temporarily
/// unavailable"`) and it was wrong on the first platform that reworded it. So
/// the signal used here is one the controller produced itself — the resource it
/// answered *"this is the one that has gone"* about, one question ago. An
/// `action` question that arrives while something is missing is a question about
/// that thing coming back.
#[derive(Default)]
pub struct Memory {
    awaiting: Mutex<Option<String>>,
}

impl Memory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember that this resource has gone. Called when a single-choice
    /// question is answered with it.
    pub fn note_gone(&self, resource_id: &str) {
        if let Ok(mut slot) = self.awaiting.lock() {
            *slot = Some(resource_id.to_string());
        }
    }

    /// What is missing, if anything — and forget it. Taken rather than read so
    /// one absence is waited on once: a second `action` question after the
    /// sender is back must not sit for eighty-five seconds.
    pub fn take_gone(&self) -> Option<String> {
        self.awaiting.lock().ok()?.take()
    }
}

/// Look until `resource_id` is in the registry again, or until `limit` passes.
///
/// Returns the last read either way, because an answer given late is still an
/// answer and the suite grades the lateness. `None` only when the controller
/// could not read at all.
pub fn watch_for(
    resource_id: &str,
    ncut: &dyn Ncut,
    limit: std::time::Duration,
    interval: std::time::Duration,
) -> Option<BTreeSet<String>> {
    let deadline = std::time::Instant::now() + limit;
    loop {
        let visible = ncut.visible()?;
        if visible.contains(resource_id) || std::time::Instant::now() >= deadline {
            return Some(visible);
        }
        std::thread::sleep(interval);
    }
}

/// The resource id behind one `answer_id`, when the candidate carried one.
fn resource_behind(question: &Question, answer_id: &str) -> Option<String> {
    question
        .candidates
        .iter()
        .find(|c| c.answer_id == answer_id)
        .and_then(|c| c.resource_id.clone())
}

/// Handle one question end to end: look, decide, post.
///
/// Separated from the socket so the whole behaviour is one call a test or an
/// example can make. Returns what was decided, whether or not it was posted.
pub fn respond(
    question: &Question,
    ncut: &dyn Ncut,
    memory: &Memory,
    agent: &ureq::Agent,
) -> Reply {
    // The registry first. The pre-test message is the only question that names
    // one, and it arrives before every question that needs it.
    if let Some(base) = query_api_url_in(&question.prose) {
        ncut.use_registry(&base);
    }

    // THE READ IS NOT SKIPPED FOR AN `action` QUESTION, and that is the whole
    // of test_02: it asks the controller to browse the registry and then grades
    // whether the Query API was actually called. A facade that answered "done"
    // without reading would fail it while looking like it passed.
    let watching = match question.test_type {
        TestType::Action => memory.take_gone(),
        _ => None,
    };
    let read = match &watching {
        Some(id) => watch_for(id, ncut, WATCH_LIMIT, WATCH_INTERVAL),
        None => ncut.visible(),
    };
    let Some(visible) = read else {
        return Reply::Decline("no registry has been named yet, so nothing was read".into());
    };

    let reply = decide(question, &visible);

    // An absence this controller has just reported is the thing the NEXT action
    // question will be about. See `Memory`.
    if let Reply::One(answer_id) = &reply
        && let Some(resource_id) = resource_behind(question, answer_id)
    {
        memory.note_gone(&resource_id);
    }

    let Some(body) = answer_body(question, &reply) else {
        return reply;
    };
    if let Err(e) = agent.post(&question.answer_uri).send_json(body) {
        // A failed post is not a different answer; it is the same answer that
        // did not arrive, and the suite will time out. Saying so here is the
        // only way anybody finds out which of the two happened.
        apk_plugin_runner::elog!(warn, "   ⚠️  [facade] answer to {} did not reach {}: {e}", question.question_id, question.answer_uri);
    }
    reply
}

/// Route one request. Pure, so the status codes are testable without a socket.
/// Returns `(status, body)`; the body is empty for the 202 the suite requires.
pub fn route(method: &str, path: &str, body: &str) -> (u16, String, Option<Incoming>) {
    let trimmed = path.trim_end_matches('/');
    let expected = format!("{ENDPOINT_PREFIX}/{FACADE_VERSION}");
    if method != "POST" {
        return (405, "this facade takes POST".into(), None);
    }
    if trimmed != expected {
        return (404, format!("no facade endpoint at {path}; try {expected}"), None);
    }
    let Ok(parsed) = serde_json::from_str::<Value>(body) else {
        return (400, "body is not JSON".into(), None);
    };
    match parse_incoming(&parsed) {
        Ok(incoming) => (202, String::new(), Some(incoming)),
        Err(why) => (400, why, None),
    }
}

/// Serve the façade on `host:port`, forever, on a thread of its own.
///
/// Returns the port actually bound — `0` means "any", and a caller that assumed
/// otherwise would tell the suite the wrong address.
///
/// A thread per connection, `Connection: close`, one request per socket: the
/// same arrangement `PROTOCOL.discovery.NMOS/SRC/bridge/src/nodeapi.rs` uses and for
/// the same reason — this answers one shape, and an HTTP server crate would be
/// a dependency bigger than the module.
///
/// **The 202 goes out before the work starts.** The suite treats a slow POST as
/// "problem contacting Testing Facade" and aborts the whole run, so answering
/// and then working is not an optimisation; it is the protocol.
pub fn serve(host: &str, port: u16, ncut: Arc<dyn Ncut>) -> std::io::Result<u16> {
    let listener = TcpListener::bind((host, port))?;
    let bound = listener.local_addr()?.port();
    // One memory for the whole run, shared by every connection: what the facade
    // reported missing on one question is what the next one asks about, and
    // each question arrives on a socket of its own.
    let memory = Arc::new(Memory::new());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let ncut = Arc::clone(&ncut);
                    let memory = Arc::clone(&memory);
                    std::thread::spawn(move || {
                        if let Err(e) = handle(stream, ncut, memory) {
                            apk_plugin_runner::elog!(warn, "   ⚠️  [facade] {e}");
                        }
                    });
                }
                Err(e) => apk_plugin_runner::elog!(warn, "   ⚠️  [facade] accept failed: {e}"),
            }
        }
    });
    Ok(bound)
}

fn handle(mut stream: TcpStream, ncut: Arc<dyn Ncut>, memory: Arc<Memory>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;

    // The body has to be read off the socket in full before the response goes
    // back, and its length is the only thing that says where it ends: this is
    // the one place a Content-Length is load-bearing rather than polite.
    let mut length = 0usize;
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0u8; length];
    if length > 0 {
        reader.read_exact(&mut body)?;
    }
    let body = String::from_utf8_lossy(&body).to_string();

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or("/");
    let path = target.split('?').next().unwrap_or("/");

    let (status, message, incoming) = route(method, path, &body);
    write!(
        stream,
        "HTTP/1.1 {status} {}\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        reason(status),
        message.len(),
    )?;
    stream.write_all(message.as_bytes())?;
    stream.flush()?;

    // Only now. See `serve`.
    match incoming {
        Some(Incoming::Ask(question)) => {
            let agent = ureq::AgentBuilder::new().build();
            let reply = respond(&question, ncut.as_ref(), memory.as_ref(), &agent);
            println!("   ❓ {} → {reply:?}", question.question_id);
        }
        Some(Incoming::Clear) => {
            // A reset ends the run. Anything still being waited on belongs to
            // the run that just finished, and carrying it into the next one
            // would make the first action question there sit for a minute.
            memory.take_gone();
            println!("   🧹 facade cleared");
        }
        None => {}
    }
    Ok(())
}

fn reason(status: u16) -> &'static str {
    match status {
        202 => "Accepted",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "OK",
    }
}

#[cfg(test)]
#[path = "facade_tests.rs"]
mod tests;
