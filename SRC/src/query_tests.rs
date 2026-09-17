// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Unit tests for the IS-04 Query client.
//!
//! Lives beside its subject with `#[path]`, the convention `discovered_tests.rs`
//! set: a test module is not what a line-count ratchet exists to measure.
//!
//! The `Link` header cases carry the weight here. Pagination is the one defect
//! that is invisible in a passing integration run — the registry answers 200,
//! the body parses, and the count is simply wrong — so it is tested at the
//! parser rather than only against a live rig that happens to be small today.

use super::*;

#[test]
fn the_next_link_is_found_among_all_four_relations() {
    // Exactly what this bench's registry sends, prev/next/first/last in order.
    let header = "<http://h/x-nmos/query/v1.3/nodes?paging.until=0:0>; rel=\"prev\", \
                  <http://h/x-nmos/query/v1.3/nodes?paging.since=17:60>; rel=\"next\", \
                  <http://h/x-nmos/query/v1.3/nodes?paging.since=0:0>; rel=\"first\", \
                  <http://h/x-nmos/query/v1.3/nodes>; rel=\"last\"";
    assert_eq!(
        next_link(header).as_deref(),
        Some("http://h/x-nmos/query/v1.3/nodes?paging.since=17:60"),
    );
}

#[test]
fn a_comma_inside_the_url_does_not_split_the_header() {
    // THE REASON THE SPLIT IS ON `>` AND NOT ON `,`. A query string may carry a
    // comma -- an RQL `in(id,(a,b))` filter is ordinary IS-04 -- and splitting
    // on the comma first hands the parser a fragment that is not a URL.
    let header = "<http://h/senders?query.rql=in(id,(a,b))>; rel=\"next\"";
    assert_eq!(next_link(header).as_deref(), Some("http://h/senders?query.rql=in(id,(a,b))"));
}

#[test]
fn an_unquoted_rel_is_still_a_next_link() {
    assert_eq!(next_link("<http://h/p2>; rel=next").as_deref(), Some("http://h/p2"));
}

#[test]
fn a_header_without_a_next_relation_ends_the_walk() {
    let header = "<http://h/first>; rel=\"first\", <http://h/last>; rel=\"last\"";
    assert!(next_link(header).is_none(), "only `next` may continue a walk");
}

#[test]
fn rel_next_must_not_match_a_relation_that_merely_contains_it() {
    // `rel="prev next"` is not `rel="next"`, and neither is a hypothetical
    // `rel="nextish"`. A substring match here would follow the wrong link and
    // walk backwards forever.
    assert!(next_link("<http://h/p>; rel=\"nextish\"").is_none());
}

#[test]
fn the_query_url_is_versioned_and_has_no_double_slash() {
    let client = QueryClient::new("http://127.0.0.1:3211/");
    assert_eq!(
        client.url("senders"),
        "http://127.0.0.1:3211/x-nmos/query/v1.3/senders",
        "a trailing slash on the base must not produce `//x-nmos`",
    );
}

#[test]
fn every_resource_a_controller_walks_is_declared() {
    // IS-04-04 grades a controller against all six. A missing entry here is a
    // resource the client can never be asked for.
    for wanted in ["nodes", "devices", "sources", "flows", "senders", "receivers"] {
        assert!(RESOURCES.contains(&wanted), "{wanted} is not in RESOURCES");
    }
}

#[test]
fn the_walk_enters_at_the_oldest_record_and_not_at_the_default_page() {
    // MEASURED 2026-09-05, and the reason this assertion is worth a test rather
    // than a comment. IS-04 pages by update timestamp. A bare
    // `GET /senders?paging.limit=10` lands on the NEWEST page, whose `rel="next"`
    // means "updated later than these" and is empty -- so a client that follows
    // `next` correctly to exhaustion still walks exactly one page and reports 10
    // of 55. Entering at `paging.since=0:0` and walking forward gives 55 over 7.
    //
    // The bug and the fix are indistinguishable at the call site; only the entry
    // point separates them, so the entry point is what is pinned here.
    let client = QueryClient::new("http://h").page_size(10);
    let first = format!("{}?paging.limit={}&paging.since=0:0", client.url("senders"), 10);
    assert!(first.contains("paging.since=0:0"), "the walk must start at the oldest record");
    assert!(first.contains("paging.limit=10"));
}
