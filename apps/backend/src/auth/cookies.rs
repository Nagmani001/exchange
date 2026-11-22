use actix_web::HttpRequest;
use base64::Engine;
use hmac::{Hmac, Mac};
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use sha2::Sha256;

use crate::config::AuthConfig;

pub const SESSION_TOKEN: &str = "session_token";
pub const DONT_REMEMBER: &str = "dont_remember";
pub const STATE: &str = "state";
const PREFIX: &str = "better-auth";
const SECURE_PREFIX: &str = "__Secure-";

const URI_COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

fn is_secure(cfg: &AuthConfig) -> bool {
    cfg.base_url.starts_with("https://")
}

pub fn cookie_name(cfg: &AuthConfig, name: &str) -> String {
    if is_secure(cfg) {
        format!("{SECURE_PREFIX}{PREFIX}.{name}")
    } else {
        format!("{PREFIX}.{name}")
    }
}

fn sign(secret: &str, value: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac accepts any key length");
    mac.update(value.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())
}

pub fn set_cookie(cfg: &AuthConfig, name: &str, value: &str, max_age: Option<i64>, signed: bool) -> String {
    let value = if signed {
        format!("{value}.{}", sign(&cfg.secret, value))
    } else {
        value.to_string()
    };
    let mut c = format!(
        "{}={}; Path=/; HttpOnly; SameSite=Lax",
        cookie_name(cfg, name),
        utf8_percent_encode(&value, URI_COMPONENT)
    );
    if let Some(age) = max_age {
        c.push_str(&format!("; Max-Age={age}"));
    }
    if is_secure(cfg) {
        c.push_str("; Secure");
    }
    if let Some(domain) = &cfg.cookie_domain {
        c.push_str(&format!("; Domain={domain}"));
    }
    c
}

pub fn delete_cookie(cfg: &AuthConfig, name: &str) -> String {
    set_cookie(cfg, name, "", Some(0), false)
}

fn raw_cookie(req: &HttpRequest, cfg: &AuthConfig, name: &str) -> Option<String> {
    let names = [
        cookie_name(cfg, name),
        format!("{SECURE_PREFIX}{PREFIX}.{name}"),
        format!("{PREFIX}.{name}"),
    ];
    names
        .iter()
        .find_map(|n| req.cookie(n).map(|c| c.value().to_string()))
}

pub fn signed_cookie(req: &HttpRequest, cfg: &AuthConfig, name: &str) -> Option<String> {
    let raw = raw_cookie(req, cfg, name)?;
    let decoded = percent_decode_str(&raw).decode_utf8().ok()?.into_owned();
    let (value, signature) = decoded.rsplit_once('.')?;
    let expected = sign(&cfg.secret, value);
    constant_time_eq(expected.as_bytes(), signature.as_bytes()).then(|| value.to_string())
}

pub fn has_cookie(req: &HttpRequest, cfg: &AuthConfig, name: &str) -> bool {
    raw_cookie(req, cfg, name).is_some()
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> AuthConfig {
        AuthConfig {
            secret: "s3cret".into(),
            base_url: "http://localhost:3001".into(),
            cookie_domain: None,
            trusted_origins: vec![],
            github: None,
            google: None,
        }
    }

    #[test]
    fn signed_cookie_round_trip() {
        let c = cfg();
        let header = set_cookie(&c, SESSION_TOKEN, "abc123", Some(10), true);
        let value = header
            .split(';')
            .next()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .to_string();
        let req = actix_web::test::TestRequest::default()
            .insert_header(("cookie", format!("better-auth.session_token={value}")))
            .to_http_request();
        assert_eq!(signed_cookie(&req, &c, SESSION_TOKEN).as_deref(), Some("abc123"));

        let tampered = actix_web::test::TestRequest::default()
            .insert_header(("cookie", "better-auth.session_token=abc124.xyz"))
            .to_http_request();
        assert_eq!(signed_cookie(&tampered, &c, SESSION_TOKEN), None);
    }

    #[test]
    fn secure_base_url_uses_secure_prefix() {
        let mut c = cfg();
        c.base_url = "https://api.example.com".into();
        c.cookie_domain = Some(".example.com".into());
        let header = set_cookie(&c, SESSION_TOKEN, "t", None, true);
        assert!(header.starts_with("__Secure-better-auth.session_token="));
        assert!(header.contains("; Secure"));
        assert!(header.contains("; Domain=.example.com"));
    }
}
