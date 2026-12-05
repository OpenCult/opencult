//! opencult-core compiled to WebAssembly.
//!
//! The browser asks the same questions and resolves the same plan as `opencult deploy`, and the
//! answers (passwords included) never leave the page. Two calls:
//!
//! - `check(manifest)` → `{ "valid": bool, "diagnostics": [..] }`
//! - `step(manifest, inputs)` → one of:
//!   - `{ "ask": { question, suggestion, error } }`: the next question to put to the deployer
//!   - `{ "done": { plan, state, show_once } }`: the resolved DeployPlan
//!   - `{ "errors": [..] }`: why it can't resolve
//!
//! `inputs` is JSON: `{ "answers": { id: string }, "use_default": [id], "state"?: State, "domain"?: string }`.
//! Call `step` again with each new answer until it returns `done`.

use std::collections::{BTreeMap, BTreeSet};

use opencult_core::generate::Host;
use opencult_core::resolve::{self, Inputs, Outcome, Source, State, Suggestion};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = crypto, js_name = getRandomValues)]
    fn get_random_values(buf: &mut [u8]);
    #[wasm_bindgen(js_namespace = Date, js_name = now)]
    fn date_now() -> f64;
}

/// The browser as a deploy target: Web Crypto randomness and the page's clock. It has no ports and
/// no domain of its own, so the port generator picks a high port and the domain is the one given.
struct BrowserHost {
    domain: Option<String>,
}

impl Host for BrowserHost {
    fn random_bytes(&mut self, buf: &mut [u8]) {
        // getRandomValues takes at most 65536 bytes per call.
        for chunk in buf.chunks_mut(65_536) {
            get_random_values(chunk);
        }
    }
    fn now(&self) -> String {
        iso8601((date_now() / 1000.0) as i64)
    }
    fn free_port(&mut self) -> Result<u16, String> {
        let mut b = [0u8; 2];
        self.random_bytes(&mut b);
        Ok(20_000 + u16::from_le_bytes(b) % 20_000)
    }
    fn primary_domain(&self) -> Option<String> {
        self.domain.clone()
    }
}

/// ISO 8601 UTC from seconds since the epoch (civil-from-days, Howard Hinnant).
fn iso8601(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[derive(Deserialize, Default)]
struct StepInputs {
    #[serde(default)]
    answers: BTreeMap<String, String>,
    #[serde(default)]
    use_default: BTreeSet<String>,
    #[serde(default)]
    state: Option<State>,
    #[serde(default)]
    domain: Option<String>,
}

fn toml_to_json(v: &toml::Value) -> Json {
    serde_json::to_value(v).unwrap_or(Json::Null)
}

/// Parse and validate a manifest.
#[wasm_bindgen]
pub fn check(manifest: &str) -> String {
    let (m, diagnostics) = opencult_core::check(manifest);
    let valid = m.is_some() && !diagnostics.iter().any(|d| d.is_error());
    json!({ "valid": valid, "diagnostics": diagnostics }).to_string()
}

/// Resolve as far as the answers allow. See the module docs for the shapes.
#[wasm_bindgen]
pub fn step(manifest: &str, inputs: &str) -> String {
    step_json(manifest, inputs).to_string()
}

fn step_json(manifest: &str, inputs: &str) -> Json {
    let (m, diagnostics) = opencult_core::check(manifest);
    let errors: Vec<String> = diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(ToString::to_string)
        .collect();
    let Some(m) = m.filter(|_| errors.is_empty()) else {
        return json!({ "errors": errors });
    };
    let given: StepInputs = match serde_json::from_str(inputs) {
        Ok(i) => i,
        Err(e) => return json!({ "errors": [format!("inputs: {e}")] }),
    };
    let resolved_inputs = Inputs {
        answers: given
            .answers
            .into_iter()
            .map(|(k, v)| (k, toml::Value::String(v)))
            .collect(),
        use_default: given.use_default,
        state: given.state,
        interactive: true,
        ..Inputs::default()
    };
    let mut host = BrowserHost {
        domain: given.domain,
    };
    match resolve::resolve(&m, &resolved_inputs, &mut host) {
        Ok(Outcome::Done(r)) => json!({ "done": *r }),
        Ok(Outcome::Ask(ask)) => {
            let suggestion = match &ask.suggestion {
                Suggestion::None => json!({ "kind": "none" }),
                Suggestion::Generated => json!({ "kind": "generated" }),
                Suggestion::Value { value, from } => json!({
                    "kind": "value",
                    "value": toml_to_json(value),
                    "shown": resolve::render(&ask.question, value),
                    "from": match from { Source::Default => "default", Source::Previous => "previous", Source::Profile => "profile" },
                }),
            };
            json!({ "ask": { "question": ask.question, "suggestion": suggestion, "error": ask.error } })
        }
        Err(d) => json!({ "errors": d.iter().map(ToString::to_string).collect::<Vec<_>>() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso8601_formats_known_times() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(1_767_225_600), "2026-01-01T00:00:00Z");
        assert_eq!(iso8601(951_782_400), "2000-02-29T00:00:00Z");
    }
}
