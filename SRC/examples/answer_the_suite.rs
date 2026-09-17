// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Stand up the AMWA Testing Façade and let `IS-04-04` drive this controller.
//!
//! An example rather than a test, for the reason every example in this crate is
//! one: it needs the conformance suite on the other end, and a test that passes
//! silently when the rig is down is worse than no test. The protocol and the
//! answering rule are unit-tested against transcribed questions in
//! `facade_tests.rs`; this is the end-to-end half.
//!
//!     cargo run -p apkaudio-nmos-control --example answer_the_suite -- 0.0.0.0 5001
//!
//! Then, with the suite reachable and this process running:
//!
//!     python3 nmos-test.py suite IS-04-04 --selection all \
//!         --host <this host> null --port 5001 0 --version v1.0 v1.3
//!
//! The first host/port/version triple is THIS façade; the second is the IS-04
//! Query API, whose `host` and `port` the suite disables for `IS-04-04` because
//! it stands up its own mock registry. That mock registry's URL arrives in the
//! prose of the first question — see `facade::query_api_url_in`, which is the
//! whole of discovery here, because `conf/UserConfig.py` turns DNS-SD off.
//!
//! **Bind `0.0.0.0`, not loopback, unless the suite is in this process's
//! network namespace.** The suite POSTs *to* this façade; a façade bound to
//! 127.0.0.1 inside one container is not reachable from another and reads to
//! the operator exactly like a façade that failed to start.

use apkaudio_nmos_control::facade::{self, LiveNcut, Ncut, FACADE_PORT, FACADE_VERSION};
use std::sync::Arc;

fn main() {
    let host = std::env::args().nth(1).unwrap_or_else(|| "0.0.0.0".into());
    let port: u16 = std::env::args()
        .nth(2)
        .and_then(|p| p.parse().ok())
        .unwrap_or(FACADE_PORT);
    // Optional third argument: a registry to start pointed at, for a bench run
    // where it is known up front. Normally left off — the pre-test question
    // names the one the suite actually built for this run, and that is the one
    // being graded.
    let ncut: Arc<dyn Ncut> = match std::env::args().nth(3) {
        Some(base) => {
            println!("   📍 starting pointed at {base}");
            Arc::new(LiveNcut::at(&base))
        }
        None => Arc::new(LiveNcut::new()),
    };

    let bound = match facade::serve(&host, port, ncut) {
        Ok(bound) => bound,
        Err(e) => {
            eprintln!("❌ could not bind {host}:{port} — {e}");
            std::process::exit(1);
        }
    };

    println!("🎛️  Testing Façade up.");
    println!("   POST http://{host}:{bound}{}/{FACADE_VERSION}", facade::ENDPOINT_PREFIX);
    println!("   Every answer is computed from a live Query API read; a question");
    println!("   this controller cannot ground is declined and nothing is posted.");
    println!("   Ctrl-C to stop.");

    // `serve` runs on its own thread so it can be embedded; this example has
    // nothing else to do, so it parks rather than spinning.
    loop {
        std::thread::park();
    }
}
