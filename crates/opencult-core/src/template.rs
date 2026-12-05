//! `${...}` placeholders: generators (`${hex:32}`) and references (`${q.domain}`, `${db.url}`).

/// A placeholder found in a string. `start..end` covers the whole `${...}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placeholder {
    pub inner: String,
    pub start: usize,
    pub end: usize,
}

/// Find `${...}` placeholders. `$$` escapes a literal `$` (so `$${x}` is plain text).
pub fn placeholders(s: &str) -> Result<Vec<Placeholder>, String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'$' {
            match b.get(i + 1) {
                Some(b'$') => {
                    i += 2;
                    continue;
                }
                Some(b'{') => {
                    let rest = &s[i + 2..];
                    let Some(close) = rest.find('}') else {
                        return Err(format!(
                            "unclosed `${{` at character {}",
                            s[..i].chars().count() + 1
                        ));
                    };
                    let inner = rest[..close].trim();
                    if inner.is_empty() {
                        return Err("empty placeholder `${}`".into());
                    }
                    if inner.contains("${") {
                        return Err("placeholders can't be nested".into());
                    }
                    let end = i + 2 + close + 1;
                    out.push(Placeholder {
                        inner: inner.to_string(),
                        start: i,
                        end,
                    });
                    i = end;
                    continue;
                }
                _ => {}
            }
        }
        i += 1;
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ref {
    /// `${q.<id>}`
    Question(String),
    /// `${<dependency>.<field>}`
    Dependency {
        name: String,
        field: String,
    },
    /// `${env.<NAME>}`
    Env(String),
    Generator(Generator),
    /// A Dokploy helper: accepted, but should be rewritten.
    DokployAlias {
        name: String,
        use_instead: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Generator {
    Hex(u32),
    Password(u32),
    Alphanum(u32),
    Base64(u32),
    Uuid,
    Int { min: i64, max: i64 },
    Port,
    Timestamp,
    Jwt { secret: String, payload: String },
    Domain,
}

impl Generator {
    /// Values from these generators are marked secret in a DeployPlan.
    pub fn is_secret(&self) -> bool {
        matches!(
            self,
            Self::Hex(_)
                | Self::Password(_)
                | Self::Alphanum(_)
                | Self::Base64(_)
                | Self::Jwt { .. }
        )
    }
}

pub const DEPENDENCY_FIELDS: &[&str] = &["url", "host", "port", "user", "password", "name"];
pub const GENERATORS: &[&str] = &[
    "hex",
    "password",
    "alphanum",
    "base64",
    "uuid",
    "int",
    "port",
    "timestamp",
    "jwt",
    "domain",
];
pub const MAX_LENGTH: u32 = 4096;

pub fn parse_ref(inner: &str) -> Result<Ref, String> {
    if let Some((prefix, rest)) = inner.split_once('.') {
        if rest.is_empty() {
            return Err(format!("`${{{inner}}}`: nothing after the dot"));
        }
        return Ok(match prefix {
            "q" => Ref::Question(rest.to_string()),
            "env" => Ref::Env(rest.to_string()),
            _ if DEPENDENCY_FIELDS.contains(&rest) => Ref::Dependency {
                name: prefix.to_string(),
                field: rest.to_string(),
            },
            _ => {
                return Err(format!(
                    "`${{{inner}}}`: unknown field `{rest}`; a dependency exposes {}",
                    DEPENDENCY_FIELDS.join(", ")
                ));
            }
        });
    }

    let (name, arg) = match inner.split_once(':') {
        Some((n, a)) => (n, Some(a)),
        None => (inner, None),
    };
    let length = |arg: Option<&str>| -> Result<u32, String> {
        let a = arg.ok_or_else(|| format!("`{name}` needs a length, e.g. `${{{name}:32}}`"))?;
        let n: u32 = a
            .parse()
            .map_err(|_| format!("`{name}:{a}`: length must be a whole number"))?;
        if n == 0 || n > MAX_LENGTH {
            return Err(format!(
                "`{name}:{a}`: length must be between 1 and {MAX_LENGTH}"
            ));
        }
        Ok(n)
    };
    let no_arg = |g: Generator| match arg {
        None => Ok(Ref::Generator(g)),
        Some(a) => Err(format!("`{name}` takes no argument (got `{a}`)")),
    };
    let alias = |use_instead| {
        Ok(Ref::DokployAlias {
            name: name.to_string(),
            use_instead,
        })
    };

    match name {
        "hex" => Ok(Ref::Generator(Generator::Hex(length(arg)?))),
        "password" => Ok(Ref::Generator(Generator::Password(length(arg)?))),
        "alphanum" => Ok(Ref::Generator(Generator::Alphanum(length(arg)?))),
        "base64" => Ok(Ref::Generator(Generator::Base64(length(arg)?))),
        "uuid" => no_arg(Generator::Uuid),
        "port" => no_arg(Generator::Port),
        "timestamp" => no_arg(Generator::Timestamp),
        "domain" => no_arg(Generator::Domain),
        "int" => {
            let a = arg.ok_or("`int` needs a range, e.g. `${int:1000-9999}`")?;
            let (lo, hi) = a
                .split_once('-')
                .ok_or(format!("`int:{a}`: expected MIN-MAX"))?;
            let min: i64 = lo
                .parse()
                .map_err(|_| format!("`int:{a}`: MIN must be a whole number"))?;
            let max: i64 = hi
                .parse()
                .map_err(|_| format!("`int:{a}`: MAX must be a whole number"))?;
            if min >= max {
                return Err(format!("`int:{a}`: MIN must be less than MAX"));
            }
            Ok(Ref::Generator(Generator::Int { min, max }))
        }
        // The forms Dokploy accepts: `jwt` (random secret, default claims), `jwt:N` (N random
        // bytes as hex, not a token), `jwt:SECRET` and `jwt:SECRET:PAYLOAD`.
        "jwt" => match arg {
            Some(n) if !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()) => {
                let n: u32 = n.parse().expect("1-3 digits");
                if n == 0 {
                    return Err("`jwt:0`: N must be at least 1".into());
                }
                Ok(Ref::Generator(Generator::Hex(n * 2)))
            }
            _ => {
                let (secret, payload) = arg
                    .unwrap_or("")
                    .split_once(':')
                    .unwrap_or((arg.unwrap_or(""), ""));
                Ok(Ref::Generator(Generator::Jwt {
                    secret: secret.into(),
                    payload: payload.into(),
                }))
            }
        },
        "hash" => alias("hex:N"),
        "randomPort" => alias("port"),
        "timestamps" | "timestampms" => alias("timestamp"),
        "email" => alias("a question with type = \"email\""),
        "username" => alias("a question with type = \"text\""),
        _ => Err(format!(
            "unknown generator `{name}`. Generators: {}. References look like `q.<id>`, `env.<NAME>` or `<dependency>.url`",
            GENERATORS.join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_placeholders_and_honours_escape() {
        let p = placeholders("redis://:${password:32}@cache:6379/$${literal}").unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].inner, "password:32");
        assert!(placeholders("${oops").is_err());
        assert!(placeholders("${}").is_err());
    }

    #[test]
    fn parses_generators_and_refs() {
        assert_eq!(parse_ref("hex:64"), Ok(Ref::Generator(Generator::Hex(64))));
        assert_eq!(
            parse_ref("int:20000-29999"),
            Ok(Ref::Generator(Generator::Int {
                min: 20000,
                max: 29999
            }))
        );
        assert_eq!(parse_ref("q.domain"), Ok(Ref::Question("domain".into())));
        assert_eq!(
            parse_ref("db.url"),
            Ok(Ref::Dependency {
                name: "db".into(),
                field: "url".into()
            })
        );
        assert!(matches!(
            parse_ref("randomPort"),
            Ok(Ref::DokployAlias { .. })
        ));
    }

    #[test]
    fn rejects_bad_generators() {
        for bad in [
            "hex",
            "hex:0",
            "hex:abc",
            "uuid:4",
            "int:9-1",
            "nope",
            "db.colour",
            "q.",
        ] {
            assert!(parse_ref(bad).is_err(), "{bad} should be rejected");
        }
    }
}
