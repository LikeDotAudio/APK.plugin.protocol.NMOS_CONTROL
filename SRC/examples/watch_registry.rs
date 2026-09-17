// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Subscribe to a live IS-04 Query API and print what the registry says changed.
//!
//! An example rather than a test, for the same reason as the others here: it
//! needs a registry on the other end, and a test that passes silently when the
//! rig is down is worse than no test. The grain DECODING is unit-tested against
//! recorded messages in `subscription_tests.rs`; this is the end-to-end proof.
//!
//!     cargo run -p apkaudio-nmos-control --example watch_registry -- \
//!         http://127.0.0.1:3211 /senders 20
//!
//! The third argument is how many seconds to watch for. It exits on its own so
//! it can be run from a check without a timeout wrapper.

use apkaudio_nmos_control::query::QueryClient;
use apkaudio_nmos_control::subscription::{EventStream, SubscriptionSpecification};
use std::time::{Duration, Instant};

fn main() {
    let base = std::env::args().nth(1).unwrap_or_else(|| "http://127.0.0.1:3211".into());
    let path = std::env::args().nth(2).unwrap_or_else(|| "/senders".into());
    let seconds: u64 = std::env::args().nth(3).and_then(|n| n.parse().ok()).unwrap_or(15);

    let client = QueryClient::new(&base);

    // Read it the polling way FIRST, so the two halves can be compared. The
    // sync grain should carry the same population, and if it does not, one of
    // the two is wrong -- which is a thing worth finding out here rather than
    // in a controller that trusts whichever it happens to use.
    let listed = match client.list(path.trim_start_matches('/')) {
        Ok(page) => {
            println!("GET {path}: {} item(s) over {} page(s)", page.items.len(), page.pages);
            page.items.len()
        }
        Err(why) => {
            eprintln!("GET {path} failed: {why}");
            std::process::exit(1);
        }
    };

    let specification = SubscriptionSpecification::new(&path);
    let subscription = match client.subscribe(&specification) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("subscribe {path} failed: {why}");
            std::process::exit(1);
        }
    };
    println!(
        "subscription {} ({}) at {}",
        subscription.id,
        if subscription.created { "created" } else { "already existed — 200, not 201" },
        subscription.ws_href
    );

    let mut stream = match EventStream::connect(&subscription) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("connect failed: {why}");
            eprintln!("  if the href names a container hostname, pass the reachable one to");
            eprintln!("  EventStream::connect_at instead — see subscription.rs, point 3.");
            std::process::exit(1);
        }
    };

    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut grains = 0;
    let mut synced = 0;
    let mut restated = 0;
    let mut news = 0;
    let mut quiet = 0;
    while Instant::now() < deadline {
        // Bounded, so the deadline is real. A registry with nothing to say is a
        // healthy registry -- `/nodes` on this bench sends its state grain and
        // then nothing at all -- and a blocking read here hung this example.
        match stream.next_batch_within(Duration::from_secs(1)) {
            Ok(None) => {
                quiet += 1;
                continue;
            }
            Ok(Some(batch)) => {
                grains += 1;
                restated += batch.events.len() - batch.changes().count();
                news += batch.changes().count();
                if batch.is_sync {
                    synced = batch.events.len();
                    println!(
                        "  STATE  {} — {} resource(s). The first grain is the state \
                         because it is FIRST; nothing in it says so.",
                        batch.topic,
                        batch.events.len()
                    );
                } else {
                    println!(
                        "  grain  {} — {} item(s), {} of them news",
                        batch.topic,
                        batch.events.len(),
                        batch.changes().count()
                    );
                    for event in batch.changes().take(8) {
                        println!("      {:?}  {}", event.change, event.path);
                    }
                }
            }
            Err(why) => {
                eprintln!("  read failed: {why}");
                break;
            }
        }
    }

    // Closing the socket IS the teardown for a non-persistent subscription — the
    // registry reaps it. `unsubscribe` is called anyway because it costs one
    // request and it is the only thing that cleans up a persistent one; it
    // treats the 403 this registry answers with as the "already handled" that it
    // is. See `subscription.rs`.
    stream.close();
    if let Err(why) = client.unsubscribe(&subscription.id) {
        eprintln!("could not delete subscription {}: {why}", subscription.id);
    }

    println!(
        "\n{grains} grain(s) in {seconds}s: {news} item(s) of news, {restated} restatement(s), \
         {quiet} quiet second(s)."
    );
    println!(
        "GET {path} said {listed}; the state grain carried {synced}{}",
        if synced == listed {
            " — they agree"
        } else {
            " — they do not, and the registry pages its state grains, so this is \
             expected on a collection larger than one page"
        }
    );
}
