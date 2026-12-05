//! `when` conditions. See "Conditional questions" in docs/03-template-spec.md.
//!
//! A condition is a TOML table:
//!   { a = true }                 a equals true
//!   { a = true, b = "x" }        all keys match (AND)
//!   { b = ["x", "y"] }           b is one of these
//!   { any = [ {...}, {...} ] }   at least one matches (OR)
//!   { not = {...} }              does not match

use std::collections::BTreeMap;

use toml::{Table, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    Is(Value),
    OneOf(Vec<Value>),
}

impl Expect {
    pub fn values(&self) -> &[Value] {
        match self {
            Self::Is(v) => std::slice::from_ref(v),
            Self::OneOf(vs) => vs,
        }
    }

    fn accepts(&self, answer: &Value) -> bool {
        self.values().iter().any(|v| values_eq(v, answer))
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Condition {
    pub all: Vec<(String, Expect)>,
    pub any: Vec<Condition>,
    pub not: Option<Box<Condition>>,
}

impl Condition {
    pub fn parse(t: &Table) -> Result<Self, String> {
        let mut c = Condition::default();
        for (key, value) in t {
            match (key.as_str(), value) {
                ("any", Value::Array(items)) => {
                    if items.is_empty() {
                        return Err("`any` must list at least one condition".into());
                    }
                    for item in items {
                        let Value::Table(t) = item else {
                            return Err(
                                "each entry in `any` must be a table like { key = value }".into()
                            );
                        };
                        c.any.push(Condition::parse(t)?);
                    }
                }
                ("any", _) => return Err("`any` must be an array of tables".into()),
                ("not", Value::Table(t)) => c.not = Some(Box::new(Condition::parse(t)?)),
                ("not", _) => return Err("`not` must be a table like { key = value }".into()),
                (_, Value::Array(values)) => {
                    if values.is_empty() {
                        return Err(format!("`{key}`: the list of accepted values is empty"));
                    }
                    if values
                        .iter()
                        .any(|v| matches!(v, Value::Array(_) | Value::Table(_)))
                    {
                        return Err(format!("`{key}`: accepted values must be plain values"));
                    }
                    c.all.push((key.clone(), Expect::OneOf(values.clone())));
                }
                (_, Value::Table(_)) => {
                    return Err(format!(
                        "`{key}`: expected a value or a list of values, not a table"
                    ));
                }
                (_, v) => c.all.push((key.clone(), Expect::Is(v.clone()))),
            }
        }
        if c.all.is_empty() && c.any.is_empty() && c.not.is_none() {
            return Err("condition is empty".into());
        }
        Ok(c)
    }

    /// Every (question id, expectation) pair in this condition, nested ones included.
    pub fn comparisons(&self) -> Vec<(&str, &Expect)> {
        let mut out: Vec<(&str, &Expect)> = self.all.iter().map(|(k, e)| (k.as_str(), e)).collect();
        for c in &self.any {
            out.extend(c.comparisons());
        }
        if let Some(c) = &self.not {
            out.extend(c.comparisons());
        }
        out
    }

    /// Question ids this condition reads.
    pub fn references(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self.comparisons().into_iter().map(|(k, _)| k).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// `answers` holds answers of visible questions only. A missing key never matches.
    pub fn matches(&self, answers: &BTreeMap<String, Value>) -> bool {
        let all_ok = self
            .all
            .iter()
            .all(|(k, e)| answers.get(k).is_some_and(|a| e.accepts(a)));
        let any_ok = self.any.is_empty() || self.any.iter().any(|c| c.matches(answers));
        let not_ok = self.not.as_ref().is_none_or(|c| !c.matches(answers));
        all_ok && any_ok && not_ok
    }
}

/// Equality that treats 2 and 2.0 as the same number.
fn values_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Integer(x), Value::Float(y)) | (Value::Float(y), Value::Integer(x)) => {
            (*x as f64) == *y
        }
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cond(src: &str) -> Condition {
        let t: Table = toml::from_str(&format!("c = {src}")).unwrap();
        let Value::Table(inner) = &t["c"] else {
            panic!()
        };
        Condition::parse(inner).unwrap()
    }

    fn answers(src: &str) -> BTreeMap<String, Value> {
        toml::from_str::<Table>(src).unwrap().into_iter().collect()
    }

    #[test]
    fn and_of_keys() {
        let c = cond(r#"{ enable_email = true, provider = "smtp" }"#);
        assert!(c.matches(&answers("enable_email = true\nprovider = 'smtp'")));
        assert!(!c.matches(&answers("enable_email = true\nprovider = 'ses'")));
        assert!(!c.matches(&answers("enable_email = true")));
    }

    #[test]
    fn one_of_values() {
        let c = cond(r#"{ provider = ["ses", "resend"] }"#);
        assert!(c.matches(&answers("provider = 'resend'")));
        assert!(!c.matches(&answers("provider = 'smtp'")));
    }

    #[test]
    fn any_and_not() {
        let c = cond(r#"{ any = [ { a = 1 }, { b = true } ], not = { c = "x" } }"#);
        assert!(c.matches(&answers("a = 1")));
        assert!(c.matches(&answers("b = true\nc = 'y'")));
        assert!(!c.matches(&answers("a = 1\nc = 'x'")));
        assert!(!c.matches(&answers("a = 2")));
    }

    #[test]
    fn int_and_float_compare_equal() {
        assert!(cond("{ n = 2 }").matches(&answers("n = 2.0")));
    }

    #[test]
    fn rejects_bad_shapes() {
        let bad = |s: &str| {
            let t: Table = toml::from_str(&format!("c = {s}")).unwrap();
            let Value::Table(inner) = &t["c"] else {
                panic!()
            };
            Condition::parse(inner).is_err()
        };
        assert!(bad("{}"));
        assert!(bad("{ any = [] }"));
        assert!(bad("{ any = { a = 1 } }"));
        assert!(bad("{ not = 1 }"));
        assert!(bad("{ a = { b = 1 } }"));
        assert!(bad("{ a = [] }"));
    }
}
