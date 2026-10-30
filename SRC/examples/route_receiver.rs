// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Stage and activate one IS-05 route, then PROVE it took by reading `/active`.
//!
//! An example, not a test: it writes to a device. Point it at the mock node in
//! `PODS/POD.protocols/PROTOCOL.discovery.NMOS/`, which exists for exactly this.
//!
//!     cargo run -p apkaudio-nmos-control --example route_receiver -- \
//!         http://127.0.0.1:3215 <receiver-id> [sender-id]

use apkaudio_nmos_control::connection::ConnectionClient;

fn main() {
    let mut args = std::env::args().skip(1);
    let base = args.next().unwrap_or_else(|| "http://127.0.0.1:3215".into());
    let Some(receiver) = args.next() else {
        eprintln!("usage: route_receiver <base-url> <receiver-id> [sender-id]");
        std::process::exit(2);
    };
    let sender = args.next();

    let client = ConnectionClient::new(&base);

    match client.active(&receiver) {
        Ok(before) => println!(
            "before  master_enable={} sender_id={}",
            before.get("master_enable").unwrap_or(&serde_json::Value::Null),
            before.get("sender_id").unwrap_or(&serde_json::Value::Null),
        ),
        Err(why) => {
            eprintln!("cannot read /active: {why}");
            std::process::exit(1);
        }
    }

    match client.stage_and_activate(&receiver, sender.as_deref(), None) {
        Ok(result) => {
            println!(
                "after   master_enable={} sender_id={}",
                result.active.get("master_enable").unwrap_or(&serde_json::Value::Null),
                result.active.get("sender_id").unwrap_or(&serde_json::Value::Null),
            );
            // The whole point. A 200 got us here either way; only this line
            // distinguishes a route from a receiver that filed the patch away.
            if result.adopted {
                println!("ADOPTED — /active agrees with what was staged");
            } else {
                println!("NOT ADOPTED — the PATCH was accepted and /active disagrees");
                std::process::exit(1);
            }
        }
        Err(why) => {
            eprintln!("activation failed: {why}");
            std::process::exit(1);
        }
    }
}
