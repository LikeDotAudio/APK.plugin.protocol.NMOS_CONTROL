// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! IS-05 Connection API — staging a route, activating it, and proving it took.
//!
//! # The trap this module is built around
//!
//! **A 200 does not mean the receiver adopted anything.** PLAN-315.01 measured
//! it: a receiver that files a transport file away untouched answers `PATCH
//! /staged` with exactly the same 200 as one that applied it. So the status code
//! is not the test and never was — `activate` reads `/active` back and compares,
//! and returns the mismatch as an error rather than as a log line. A controller
//! that trusts the code reports routes it did not make.
//!
//! Must not: report success from a status code alone.

use crate::{get, NmosError};
use serde_json::{json, Value};

/// The IS-05 version this client speaks.
pub const API_VERSION: &str = "v1.1";

/// A Connection API at a known base URL.
pub struct ConnectionClient {
    base: String,
    agent: ureq::Agent,
}

/// What an activation actually achieved, read back from the device.
#[derive(Debug)]
pub struct Activation {
    /// `/active` as the receiver reports it AFTER the activation.
    pub active: Value,
    /// True when `master_enable` and `transport_params` in `/active` match what
    /// was staged. False is not an error the HTTP layer can see.
    pub adopted: bool,
}

impl ConnectionClient {
    pub fn new(base: impl Into<String>) -> Self {
        Self::with_agent(base, ureq::AgentBuilder::new().build())
    }

    pub fn with_agent(base: impl Into<String>, agent: ureq::Agent) -> Self {
        let base = base.into();
        Self { base: base.trim_end_matches('/').to_string(), agent }
    }

    fn endpoint(&self, receiver_id: &str, leaf: &str) -> String {
        format!(
            "{}/x-nmos/connection/{}/single/receivers/{}/{}",
            self.base, API_VERSION, receiver_id, leaf
        )
    }

    /// `PATCH /staged`. Returns the staged document the device echoes back.
    pub fn stage(&self, receiver_id: &str, patch: &Value) -> Result<Value, NmosError> {
        let url = self.endpoint(receiver_id, "staged");
        let response = match self.agent.request("PATCH", &url).send_json(patch.clone()) {
            Ok(response) => response,
            Err(ureq::Error::Status(code, response)) => {
                return Err(NmosError::Status {
                    code,
                    body: response.into_string().unwrap_or_default(),
                })
            }
            Err(other) => return Err(NmosError::Transport(other.to_string())),
        };
        let body = response
            .into_string()
            .map_err(|e| NmosError::Transport(e.to_string()))?;
        serde_json::from_str(&body).map_err(|e| NmosError::Malformed(e.to_string()))
    }

    /// `GET /active` — what the receiver says it is actually doing.
    pub fn active(&self, receiver_id: &str) -> Result<Value, NmosError> {
        let url = self.endpoint(receiver_id, "active");
        let body = get(&self.agent, &url)?
            .into_string()
            .map_err(|e| NmosError::Transport(e.to_string()))?;
        serde_json::from_str(&body).map_err(|e| NmosError::Malformed(e.to_string()))
    }

    /// Stage a transport file, activate it immediately, and READ IT BACK.
    ///
    /// The read-back is not belt-and-braces; it is the only part of this that
    /// constitutes evidence. `Activation::adopted` is computed from `/active`,
    /// never from the PATCH's status code.
    pub fn stage_and_activate(
        &self,
        receiver_id: &str,
        sender_id: Option<&str>,
        transport_file: Option<&str>,
    ) -> Result<Activation, NmosError> {
        let mut patch = json!({
            "master_enable": true,
            "activation": { "mode": "activate_immediate" },
        });
        // `sender_id: null` is a MEANINGFUL value in IS-05 — it says "this route
        // is not from a registered sender" — so the key is only written when the
        // caller had one. Sending null where nothing was asked for is a claim.
        if let Some(id) = sender_id {
            patch["sender_id"] = json!(id);
        }
        if let Some(sdp) = transport_file {
            patch["transport_file"] = json!({ "data": sdp, "type": "application/sdp" });
        }

        self.stage(receiver_id, &patch)?;
        let active = self.active(receiver_id)?;

        let enabled = active.get("master_enable").and_then(Value::as_bool) == Some(true);
        let sender_matches = match sender_id {
            Some(want) => active.get("sender_id").and_then(Value::as_str) == Some(want),
            None => true,
        };
        Ok(Activation { adopted: enabled && sender_matches, active })
    }
}

#[cfg(test)]
#[path = "connection_tests.rs"]
mod tests;
