use anyhow::{Context, Result};
use http::{HeaderMap, HeaderValue};
use rilgate_challenge::{ChallengeService, authorization::binding::BindingInput};
use rilgate_config::{Config, Environment};

pub fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
  cookie_values(headers, name).next()
}

fn cookie_values<'a>(headers: &'a HeaderMap, name: &str) -> impl Iterator<Item = &'a str> {
  headers
    .get_all(http::header::COOKIE)
    .iter()
    .filter_map(|header| header.to_str().ok())
    .flat_map(|raw| raw.split(';'))
    .filter_map(move |pair| {
      let (key, value) = pair.trim().split_once('=')?;
      (key == name).then_some(value)
    })
}

/// The authentication token of a request to `host`.
pub(crate) fn auth_token<'a>(
  service: &ChallengeService,
  cfg: &Config,
  headers: &'a HeaderMap,
  host: &str,
  binding: &BindingInput<'_>,
) -> Option<&'a str> {
  service.select_auth_token(
    cookie_values(headers, &cfg.pow.auth_cookie_name),
    host,
    binding,
  )
}

pub fn auth_cookie_header(
  service: &ChallengeService,
  cfg: &Config,
  token: &str,
  host: &str,
  binding: &BindingInput<'_>,
) -> Result<HeaderValue> {
  let claims = service.verify_auth_token(token, host, binding)?;
  issued_cookie_header(cfg, token, host, claims.expires_at)
}

pub(crate) fn issued_cookie_header(
  cfg: &Config,
  token: &str,
  host: &str,
  expires_at: i64,
) -> Result<HeaderValue> {
  let now = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)?
    .as_secs() as i64;
  let secure = if matches!(cfg.env, Environment::Production) {
    "; Secure"
  } else {
    ""
  };
  let domain = cfg
    .pow
    .auth_domains
    .shared_by(host)
    .map(|domain| format!("; Domain={domain}"))
    .unwrap_or_default();
  HeaderValue::from_str(&format!(
    "{}={token}; Path=/{domain}; HttpOnly; SameSite=Lax; Max-Age={}{}",
    cfg.pow.auth_cookie_name,
    (expires_at - now).max(0),
    secure
  ))
  .context("Unable to build authentication cookie")
}
