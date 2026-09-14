// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Walk a live IS-04 Query API and print what each collection actually holds.
//!
//! An example rather than a test: it needs a registry on the other end, and a
//! test that silently passes when the rig is down is worse than no test.
//!
//!     cargo run -p apkaudio-nmos-control --example walk_registry -- http://127.0.0.1:3211

use apkaudio_nmos_control::query::{QueryClient, RESOURCES};

fn main() {
    let base = std::env::args().nth(1).unwrap_or_else(|| "http://127.0.0.1:3211".into());
    // One item per page unless told otherwise: the point of this example is to
    // exercise the pagination walk, and a page big enough to hold the answer
    // proves nothing about it.
    let per_page: usize = std::env::args().nth(2).and_then(|n| n.parse().ok()).unwrap_or(1);
    let client = QueryClient::new(&base).page_size(per_page);
    println!("IS-04 Query at {base}, asking for {per_page} per page");
    for resource in RESOURCES {
        match client.list(resource) {
            Ok(page) => println!(
                "  {:<10} {:>4} item(s) over {} page(s){}",
                resource,
                page.items.len(),
                page.pages,
                match page.server_limit {
                    // The number that makes the walk worth doing: one naive GET
                    // would have stopped here and answered 200.
                    Some(limit) if page.items.len() > limit =>
                        format!("  — a single page would have reported {limit}"),
                    _ => String::new(),
                },
            ),
            Err(why) => println!("  {resource:<10} FAILED: {why}"),
        }
    }
}
