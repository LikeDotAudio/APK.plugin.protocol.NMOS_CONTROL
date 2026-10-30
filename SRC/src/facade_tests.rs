// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Questions, transcribed from the suite image this bench is pinned to.
//!
//! **Every fixture below is the shape `send_testing_facade_questions` builds**,
//! read out of `amwa/nmos-testing@sha256:99a411d…` — the digest in
//! `PODS/POD.protocols/PROTOCOL.discovery.NMOS/Docker/Dockerfile` — rather than written from a
//! description of it. `subscription_tests.rs` says at length why that
//! distinction is the one this crate keeps getting bitten by: a fixture invented
//! from the same belief as the code confirms the belief and nothing else.
//!
//! The end-to-end run is `examples/answer_the_suite.rs` against the live suite; a test
//! that needs the rig up is a test that passes silently when the rig is down.

use super::*;

/// The pre-test message. `test_type: action`, no candidates, and the **only**
/// question in the suite that names the mock registry — in its prose, as a bare
/// URL. `ControllerTest::pre_tests_message`.
const PRE_TEST: &str = r#"{
  "test_type": "action",
  "question_id": "pre_tests_message",
  "name": "pre_tests_message",
  "description": "These tests validate an NMOS Controller under Test (NCuT).",
  "question": "These tests validate an NMOS Controller under Test (NCuT).\n\nA Test AMWA IS-04 reference Registry is available on the network.\n\nIt is possible to reach the Registry via the following URL:\n\nhttp://10.0.2.15:5102/x-nmos/query/v1.3\n\nPlease ensure the NCuT has located the test AMWA IS-04 Registry before clicking the 'Next' button.\n",
  "answers": [],
  "timeout": 600,
  "answer_uri": "http://10.0.2.15:5000/x-nmos/testanswer/v1.0",
  "metadata": {"test_class": "IS0404Test"}
}"#;

/// `IS0404Test::test_03` — which senders are registered. Three of the six mock
/// senders are, and the suite compares the returned `answer_id` list against
/// exactly those. `possible_answers` is the shape built at `IS0404Test.py:145`.
const TEST_03: &str = r#"{
  "test_type": "multi_choice",
  "question_id": "test_03",
  "name": "test_03",
  "description": "Query API should be able to discover all the senders that are registered in the Registry",
  "question": "The NCuT should be able to discover all the Senders that are registered in the Registry.\n\nRefresh the NCuT's list of Senders and select the ones that are available from the following list.",
  "answers": [
    {"answer_id": "answer_0", "display_answer": "s1/palin (Mock sender 1, 3b8be755-08ff-452b-b217-c9151eb21193)", "resource": {"id": "3b8be755-08ff-452b-b217-c9151eb21193", "label": "s1/palin", "description": "Mock sender 1"}},
    {"answer_id": "answer_1", "display_answer": "s2/cleese (Mock sender 2, 5b6be755-08ff-452b-b217-c9151eb21194)", "resource": {"id": "5b6be755-08ff-452b-b217-c9151eb21194", "label": "s2/cleese", "description": "Mock sender 2"}},
    {"answer_id": "answer_2", "display_answer": "s3/jones (Mock sender 3, 7c8be755-08ff-452b-b217-c9151eb21195)", "resource": {"id": "7c8be755-08ff-452b-b217-c9151eb21195", "label": "s3/jones", "description": "Mock sender 3"}}
  ],
  "timeout": 600,
  "answer_uri": "http://10.0.2.15:5000/x-nmos/testanswer/v1.0"
}"#;

/// `IS0404Test::test_05` part 1 — which sender was put offline. The candidates
/// are the senders that **were** registered a moment ago; the expected answer is
/// the one the suite has since deleted. `IS0404Test.py:246`.
const TEST_05_1: &str = r#"{
  "test_type": "single_choice",
  "question_id": "test_05_1",
  "name": "test_05",
  "description": "Registry can be dynamically updated and the NCuT can respond",
  "question": "Please refresh your NCuT and select the sender which has been put 'offline'.",
  "answers": [
    {"answer_id": "answer_0", "display_answer": "s1/palin (Mock sender 1, 3b8be755-08ff-452b-b217-c9151eb21193)", "resource": {"id": "3b8be755-08ff-452b-b217-c9151eb21193", "label": "s1/palin", "description": "Mock sender 1"}},
    {"answer_id": "answer_1", "display_answer": "s2/cleese (Mock sender 2, 5b6be755-08ff-452b-b217-c9151eb21194)", "resource": {"id": "5b6be755-08ff-452b-b217-c9151eb21194", "label": "s2/cleese", "description": "Mock sender 2"}}
  ],
  "timeout": 600,
  "answer_uri": "http://10.0.2.15:5000/x-nmos/testanswer/v1.0"
}"#;

fn ask(fixture: &str) -> Question {
    match parse_incoming(&serde_json::from_str(fixture).expect("fixture is JSON"))
        .expect("fixture is a valid question")
    {
        Incoming::Ask(q) => q,
        Incoming::Clear => panic!("fixture is a question, not a clear"),
    }
}

fn seen(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_clear_is_recognised_before_the_required_fields_are_checked() {
    // It carries none of the seven. Checking fields first would 400 every
    // end-of-run reset, and the suite would report a broken facade at the exact
    // moment the run finished cleanly.
    let clear = serde_json::json!({"clear": "True"});
    assert!(matches!(parse_incoming(&clear), Ok(Incoming::Clear)));
}

#[test]
fn a_missing_field_is_refused_in_the_suites_own_words() {
    let mut body: Value = serde_json::from_str(TEST_03).expect("fixture is JSON");
    body.as_object_mut().expect("an object").remove("answer_uri");
    assert_eq!(parse_incoming(&body).unwrap_err(), "Missing answer_uri");
}

#[test]
fn a_valid_question_is_accepted_with_202_and_an_empty_body() {
    // Not 200, and not a body. `send_testing_facade_questions` raises
    // TestingFacadeException on anything but 202 and aborts the whole run.
    let (status, message, incoming) =
        route("POST", "/x-nmos/testquestion/v1.0/", TEST_03);
    assert_eq!(status, 202);
    assert!(message.is_empty());
    assert!(matches!(incoming, Some(Incoming::Ask(_))));
}

#[test]
fn the_endpoint_is_the_one_the_suite_builds_and_not_a_neighbour() {
    // NMOSTesting.py appends `x-nmos/<api_key>/<version>/` to the base URL, so
    // the path is fixed by the suite and a facade that served a nearby one
    // would look like a facade that is not running.
    assert_eq!(route("POST", "/x-nmos/testquestion/v1.0", TEST_03).0, 202);
    assert_eq!(route("POST", "/x-nmos/testanswer/v1.0", TEST_03).0, 404);
    assert_eq!(route("GET", "/x-nmos/testquestion/v1.0", TEST_03).0, 405);
}

#[test]
fn the_registry_url_is_read_out_of_the_pre_test_prose_and_nowhere_else() {
    // THIS IS THE WHOLE OF DISCOVERY when DNS-SD is off, which is what
    // conf/UserConfig.py sets. Nothing in the question JSON names the mock
    // registry: it is in the human-facing sentence and only there.
    let pre = ask(PRE_TEST);
    assert_eq!(query_api_url_in(&pre.prose).as_deref(), Some("http://10.0.2.15:5102"));

    // And the authority alone — QueryClient appends `/x-nmos/query/v1.3/`
    // itself, so carrying the path through would double it.
    assert!(!query_api_url_in(&pre.prose).expect("a url").contains("x-nmos"));

    // A question that names no registry does not invent one.
    assert_eq!(query_api_url_in(&ask(TEST_03).prose), None);
}

#[test]
fn a_multi_choice_answer_is_every_candidate_the_registry_still_holds() {
    let q = ask(TEST_03);
    let visible = seen(&[
        "3b8be755-08ff-452b-b217-c9151eb21193",
        "7c8be755-08ff-452b-b217-c9151eb21195",
        // A resource the question did not offer. It must not leak into the
        // answer: the suite compares list lengths first and would fail on it.
        "aaaaaaaa-0000-0000-0000-000000000000",
    ]);
    assert_eq!(
        decide(&q, &visible),
        Reply::Many(vec!["answer_0".into(), "answer_2".into()])
    );
}

#[test]
fn a_multi_choice_answer_may_be_empty_and_that_is_not_a_decline() {
    // `wait_for_testing_facade` turns a null multi_choice response into `[]`,
    // so an empty list is a real answer the suite understands — and "none of
    // these are registered" is a thing a registry can legitimately be saying.
    assert_eq!(decide(&ask(TEST_03), &seen(&[])), Reply::Many(vec![]));
}

#[test]
fn a_single_choice_answer_is_the_candidate_that_has_gone() {
    // test_05 offers only senders that WERE registered and asks which one was
    // taken offline. The answer is the absence, not the presence.
    let q = ask(TEST_05_1);
    let visible = seen(&["3b8be755-08ff-452b-b217-c9151eb21193"]);
    assert_eq!(decide(&q, &visible), Reply::One("answer_1".into()));
}

#[test]
fn a_single_choice_with_nothing_missing_declines_rather_than_guessing() {
    // Two ways to be wrong here, and both are declines: everything still
    // present means the read was stale, and two absences means the question
    // cannot be answered with one id. A guess would produce a PASS or a FAIL
    // that graded this facade instead of the client.
    let q = ask(TEST_05_1);
    let all = seen(&[
        "3b8be755-08ff-452b-b217-c9151eb21193",
        "5b6be755-08ff-452b-b217-c9151eb21194",
    ]);
    assert!(matches!(decide(&q, &all), Reply::Decline(_)));
    assert!(matches!(decide(&q, &seen(&[])), Reply::Decline(_)));
}

#[test]
fn an_action_is_answered_with_null_and_a_choice_never_is() {
    // The three shapes `nmos-testing-facade.py::index` builds: a list for
    // multi_choice, a bare string for single_choice, null for action.
    let pre = ask(PRE_TEST);
    let acted = answer_body(&pre, &Reply::Acted).expect("an action is posted");
    assert_eq!(acted["answer_response"], Value::Null);
    assert_eq!(acted["question_id"], "pre_tests_message");

    let q = ask(TEST_03);
    assert!(answer_body(&q, &Reply::Many(vec!["answer_0".into()])).expect("posted")
        ["answer_response"]
        .is_array());
    assert!(answer_body(&q, &Reply::One("answer_1".into())).expect("posted")["answer_response"]
        .is_string());
}

#[test]
fn a_decline_posts_nothing_at_all() {
    // The suite times the question out and records it. That is a worse number
    // than a pass and a far better one than an answer nothing supported.
    assert!(answer_body(&ask(TEST_03), &Reply::Decline("no idea".into())).is_none());
}

#[test]
fn a_test_type_this_facade_does_not_know_is_declined_and_not_refused() {
    // 400 would abort the run. The suite is entitled to grow a fourth type;
    // one unanswerable question is the correct cost of that.
    let mut body: Value = serde_json::from_str(TEST_03).expect("fixture is JSON");
    body["test_type"] = serde_json::json!("free_text");
    let Ok(Incoming::Ask(q)) = parse_incoming(&body) else {
        panic!("an unknown type is still a well-formed question");
    };
    assert!(matches!(decide(&q, &seen(&[])), Reply::Decline(_)));
}

#[test]
fn a_controller_that_could_not_look_declines_instead_of_answering_empty() {
    // "I looked and there is nothing" and "I could not look" grade
    // differently, and only the first of them is an answer.
    struct Blind;
    impl Ncut for Blind {
        fn use_registry(&self, _base: &str) {}
        fn visible(&self) -> Option<BTreeSet<String>> {
            None
        }
    }
    let agent = ureq::AgentBuilder::new().build();
    assert!(matches!(
        respond(&ask(TEST_03), &Blind, &Memory::new(), &agent),
        Reply::Decline(_)
    ));
}

#[test]
fn the_registry_named_in_the_prose_is_the_one_the_controller_is_pointed_at() {
    use std::sync::Mutex;
    struct Spy(Mutex<Vec<String>>);
    impl Ncut for Spy {
        fn use_registry(&self, base: &str) {
            self.0.lock().expect("lock").push(base.to_string());
        }
        fn visible(&self) -> Option<BTreeSet<String>> {
            None
        }
    }
    let spy = Spy(Mutex::new(Vec::new()));
    let agent = ureq::AgentBuilder::new().build();
    respond(&ask(PRE_TEST), &spy, &Memory::new(), &agent);
    assert_eq!(spy.0.lock().expect("lock").as_slice(), ["http://10.0.2.15:5102"]);
}

#[test]
fn the_absence_this_facade_just_reported_is_what_it_then_waits_for() {
    // IS-04-04 test_05 in three questions: an action, then "which sender went
    // offline", then "press Next as soon as it is back". The third carries NO
    // machine-readable signal that it is a wait — only its prose says so, and
    // this crate has been bitten once already by matching on an English
    // sentence. The signal used instead is this facade's own previous answer.
    let memory = Memory::new();
    assert_eq!(memory.take_gone(), None);

    let q = ask(TEST_05_1);
    let visible = seen(&["3b8be755-08ff-452b-b217-c9151eb21193"]);
    let Reply::One(answer_id) = decide(&q, &visible) else {
        panic!("test_05 part 1 is a single choice");
    };
    let resource = q
        .candidates
        .iter()
        .find(|c| c.answer_id == answer_id)
        .and_then(|c| c.resource_id.clone())
        .expect("the candidate names a resource");
    memory.note_gone(&resource);

    // Taken, not read: a second action question after it is back must not sit
    // out the whole watch window.
    assert_eq!(memory.take_gone().as_deref(), Some("5b6be755-08ff-452b-b217-c9151eb21194"));
    assert_eq!(memory.take_gone(), None);
}

#[test]
fn a_watch_returns_as_soon_as_the_resource_is_back() {
    // The suite grades the LATENCY between the sender returning and the answer,
    // so the loop must not run to its deadline once it has what it waited for.
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Returning(AtomicUsize);
    impl Ncut for Returning {
        fn use_registry(&self, _base: &str) {}
        fn visible(&self) -> Option<BTreeSet<String>> {
            // Absent for the first two looks, then back.
            if self.0.fetch_add(1, Ordering::SeqCst) < 2 {
                Some(seen(&["other"]))
            } else {
                Some(seen(&["other", "back-again"]))
            }
        }
    }
    let ncut = Returning(AtomicUsize::new(0));
    let started = std::time::Instant::now();
    let found = watch_for(
        "back-again",
        &ncut,
        std::time::Duration::from_secs(30),
        std::time::Duration::from_millis(10),
    )
    .expect("a controller that can look");
    assert!(found.contains("back-again"));
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(ncut.0.load(Ordering::SeqCst), 3);
}

#[test]
fn a_watch_that_never_sees_it_return_still_answers() {
    // An answer given late is still an answer, and the suite grades the
    // lateness. Sitting silent instead would turn a FAIL into a timeout, which
    // tells the next reader strictly less.
    struct Never;
    impl Ncut for Never {
        fn use_registry(&self, _base: &str) {}
        fn visible(&self) -> Option<BTreeSet<String>> {
            Some(seen(&["other"]))
        }
    }
    let found = watch_for(
        "never-coming",
        &Never,
        std::time::Duration::from_millis(20),
        std::time::Duration::from_millis(5),
    )
    .expect("a controller that can look");
    assert!(!found.contains("never-coming"));
}
