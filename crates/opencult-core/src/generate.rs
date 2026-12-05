//! Running generators. Randomness, time and ports come from a [`Host`], so core stays
//! deterministic in tests and portable to WASM (the browser supplies its own Host).

use crate::template::Generator;

/// What a deploy target provides to the resolver.
pub trait Host {
    /// Fill `buf` with cryptographically secure random bytes.
    fn random_bytes(&mut self, buf: &mut [u8]);
    /// Current time, ISO 8601 UTC.
    fn now(&self) -> String;
    /// A free port on the target.
    fn free_port(&mut self) -> Result<u16, String>;
    /// The primary domain the target assigns, for `${domain}`.
    fn primary_domain(&self) -> Option<String>;
}

const ALPHANUM: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const HEX: &[u8; 16] = b"0123456789abcdef";
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn run(g: &Generator, host: &mut dyn Host) -> Result<String, String> {
    Ok(match g {
        Generator::Hex(n) => hex(host, *n as usize),
        Generator::Password(n) | Generator::Alphanum(n) => alphanum(host, *n as usize),
        Generator::Base64(n) => base64(&bytes(host, *n as usize)),
        Generator::Uuid => uuid_v4(host),
        Generator::Int { min, max } => int(host, *min, *max).to_string(),
        Generator::Port => host.free_port()?.to_string(),
        Generator::Timestamp => host.now(),
        Generator::Domain => host
            .primary_domain()
            .ok_or("this target has no domain for `${domain}`; pass one with --domain or ask with a `domain` question")?,
        // Needs other values (its secret and payload), so the resolver signs it with `jwt`.
        Generator::Jwt { .. } => return Err("`jwt` is resolved with its secret and payload".into()),
    })
}

/// An HS256 JWT, compatible with Dokploy's `${jwt:SECRET:PAYLOAD}`: `payload` is a JSON object;
/// `iat` (now) and `exp` (ten years on) are added when it doesn't set them.
pub fn jwt(secret: &str, payload: &str, now_unix: i64) -> Result<String, String> {
    let mut claims: serde_json::Map<String, serde_json::Value> = match payload.trim() {
        "" => serde_json::Map::new(),
        p => {
            serde_json::from_str(p).map_err(|e| format!("jwt payload isn't a JSON object: {e}"))?
        }
    };
    claims.entry("iat").or_insert(now_unix.into());
    claims
        .entry("exp")
        .or_insert((now_unix + 10 * 365 * 86_400).into());
    let header = base64url(br#"{"alg":"HS256","typ":"JWT"}"#);
    let body = base64url(
        serde_json::to_string(&claims)
            .expect("claims serialize")
            .as_bytes(),
    );
    Ok(format!(
        "{header}.{body}.{}",
        hs256(secret, &format!("{header}.{body}"))
    ))
}

fn hs256(secret: &str, signing_input: &str) -> String {
    use hmac::{Hmac, Mac};
    let mut mac =
        Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes any key length");
    mac.update(signing_input.as_bytes());
    base64url(&mac.finalize().into_bytes())
}

fn base64url(data: &[u8]) -> String {
    base64(data)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

/// Seconds since the Unix epoch for an ISO 8601 UTC time such as `2026-01-01T00:00:00Z` (what [`Host::now`] returns).
pub fn unix_seconds(iso: &str) -> Result<i64, String> {
    let bad = || format!("not an ISO 8601 UTC time: {iso}");
    let num = |r: std::ops::Range<usize>| {
        iso.get(r)
            .and_then(|s| s.parse::<i64>().ok())
            .ok_or_else(bad)
    };
    let (y, m, d, hh, mm, ss) = (
        num(0..4)?,
        num(5..7)?,
        num(8..10)?,
        num(11..13)?,
        num(14..16)?,
        num(17..19)?,
    );
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Ok((era * 146_097 + doe - 719_468) * 86_400 + hh * 3600 + mm * 60 + ss)
}

fn bytes(host: &mut dyn Host, n: usize) -> Vec<u8> {
    let mut b = vec![0; n];
    host.random_bytes(&mut b);
    b
}

pub fn hex(host: &mut dyn Host, n: usize) -> String {
    bytes(host, n.div_ceil(2))
        .iter()
        .flat_map(|b| {
            [
                HEX[(b >> 4) as usize] as char,
                HEX[(b & 15) as usize] as char,
            ]
        })
        .take(n)
        .collect()
}

/// Uniform over [A-Za-z0-9]. Bytes >= 248 are rejected so every character is equally likely.
pub fn alphanum(host: &mut dyn Host, n: usize) -> String {
    let mut out = String::with_capacity(n);
    let mut buf = [0u8; 64];
    while out.len() < n {
        host.random_bytes(&mut buf);
        for &b in &buf {
            if b < 248 {
                out.push(ALPHANUM[(b % 62) as usize] as char);
                if out.len() == n {
                    break;
                }
            }
        }
    }
    out
}

pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn uuid_v4(host: &mut dyn Host) -> String {
    let mut b = [0u8; 16];
    host.random_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// Uniform in [min, max], by rejection sampling.
fn int(host: &mut dyn Host, min: i64, max: i64) -> i64 {
    let span = (i128::from(max) - i128::from(min) + 1) as u128;
    let mut next = || {
        let mut b = [0u8; 8];
        host.random_bytes(&mut b);
        u64::from_le_bytes(b)
    };
    if span > u128::from(u64::MAX) {
        return next() as i64;
    }
    let span = span as u64;
    let limit = u64::MAX - u64::MAX % span;
    loop {
        let r = next();
        if r < limit {
            return (i128::from(min) + i128::from(r % span)) as i64;
        }
    }
}

/// Deterministic Host for tests.
#[cfg(test)]
pub(crate) struct TestHost(pub u64);

#[cfg(test)]
impl Host for TestHost {
    fn random_bytes(&mut self, buf: &mut [u8]) {
        for b in buf {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            *b = self.0 as u8;
        }
    }
    fn now(&self) -> String {
        "2026-01-01T00:00:00Z".into()
    }
    fn free_port(&mut self) -> Result<u16, String> {
        Ok(40000)
    }
    fn primary_domain(&self) -> Option<String> {
        Some("app.test".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes() {
        let mut h = TestHost(42);
        let x = hex(&mut h, 31);
        assert_eq!(x.len(), 31);
        assert!(x.chars().all(|c| c.is_ascii_hexdigit()));
        let p = alphanum(&mut h, 100);
        assert_eq!(p.len(), 100);
        assert!(p.chars().all(|c| c.is_ascii_alphanumeric()));
        let u = uuid_v4(&mut h);
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        for _ in 0..200 {
            let n = int(&mut h, 5, 7);
            assert!((5..=7).contains(&n));
        }
    }

    #[test]
    fn hs256_matches_the_jwt_io_example() {
        let input = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiaWF0IjoxNTE2MjM5MDIyfQ";
        assert_eq!(
            hs256("your-256-bit-secret", input),
            "SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c"
        );
    }

    #[test]
    fn jwt_fills_in_iat_and_exp() {
        let t = jwt("s", r#"{"role":"anon","iss":"supabase"}"#, 1_700_000_000).unwrap();
        let body = t.split('.').nth(1).unwrap();
        assert_eq!(
            body,
            base64url(br#"{"exp":2015360000,"iat":1700000000,"iss":"supabase","role":"anon"}"#)
        );
        assert!(jwt("s", "not json", 0).is_err());
        assert_eq!(unix_seconds("2026-01-01T00:00:00Z").unwrap(), 1_767_225_600);
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (input, expected) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(input.as_bytes()), expected);
        }
    }
}
