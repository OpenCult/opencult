//! The question flow: which questions are visible for a set of answers.

use std::collections::{BTreeMap, HashMap};

use toml::Value;

use crate::condition::Condition;
use crate::manifest::Question;

/// For each question, in order, whether it's shown.
///
/// A question is visible when every question its `when` refers to is visible and
/// the condition matches. Hiding cascades: hide a toggle and everything that depends
/// on it disappears, even through `not`.
pub fn visibility(questions: &[Question], answers: &BTreeMap<String, Value>) -> Vec<bool> {
    let mut visible: HashMap<&str, bool> = HashMap::new();
    let mut seen: BTreeMap<String, Value> = BTreeMap::new();
    let mut out = Vec::with_capacity(questions.len());
    for q in questions {
        let shown = match &q.when {
            None => true,
            Some(t) => match Condition::parse(t) {
                Ok(c) => {
                    c.references()
                        .iter()
                        .all(|r| visible.get(r).copied().unwrap_or(false))
                        && c.matches(&seen)
                }
                Err(_) => false,
            },
        };
        visible.insert(&q.id, shown);
        if shown && let Some(a) = answers.get(&q.id) {
            seen.insert(q.id.clone(), a.clone());
        }
        out.push(shown);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Qs {
        questions: Vec<Question>,
    }

    const QS: &str = r#"
[[questions]]
id = "enable_email"
type = "toggle"
prompt = "Send email?"

[[questions]]
id = "provider"
type = "select"
prompt = "Provider"
options = ["smtp", "ses"]
when = { enable_email = true }

[[questions]]
id = "smtp_host"
type = "text"
prompt = "SMTP host"
when = { provider = "smtp" }

[[questions]]
id = "no_provider_note"
type = "text"
prompt = "Shown when provider isn't smtp"
when = { not = { provider = "smtp" } }
"#;

    fn run(answers: &str) -> Vec<bool> {
        let qs: Qs = toml::from_str(QS).unwrap();
        let a: BTreeMap<String, Value> = toml::from_str::<toml::Table>(answers)
            .unwrap()
            .into_iter()
            .collect();
        visibility(&qs.questions, &a)
    }

    #[test]
    fn shows_dependents_when_on() {
        assert_eq!(
            run("enable_email = true\nprovider = 'smtp'"),
            [true, true, true, false]
        );
        assert_eq!(
            run("enable_email = true\nprovider = 'ses'"),
            [true, true, false, true]
        );
    }

    #[test]
    fn hiding_cascades_even_through_not() {
        // provider still has a stale answer, but it's hidden, so nothing below it shows.
        assert_eq!(
            run("enable_email = false\nprovider = 'smtp'"),
            [true, false, false, false]
        );
    }
}
