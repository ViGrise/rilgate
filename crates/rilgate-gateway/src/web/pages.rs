use crate::{runtime::state::AppState, transport::context::request_host};
use http::{HeaderMap, HeaderValue, Uri};
#[allow(clippy::too_many_arguments)]
pub fn render_challenge_page(
  state: &AppState,
  issued: rilgate_challenge::IssuedToken<rilgate_challenge::challenge::Presentation>,
  headers: &HeaderMap,
  uri: &Uri,
  json: bool,
  embedded: bool,
  verified: bool,
  retry_after: Option<u64>,
  open_graph: &[rilgate_web::templates::context::OpenGraphTag],
  client_ip: Option<std::net::IpAddr>,
) -> (String, String, Option<String>) {
  use rilgate_web::templates::context::PublicChallengeInfo;
  let snapshot = state.web.current();
  let locale = negotiate_locale(&snapshot, headers, uri);
  let now = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .unwrap_or_default()
    .as_secs() as i64;
  let pow = issued.claims.presented_pow().ok();
  let hook = match issued.claims.presented() {
    rilgate_protocol::ChallengeStep::Hook(_) => Some(
      public_hook(state, &issued.claims, &issued.token, &locale).expect("Validated hook templates"),
    ),
    _ => None,
  };
  let solver_module_path = solver_module_path(
    state,
    pow.map_or(rilgate_protocol::PowAlgorithm::Fast, |p| p.algorithm),
  )
  .expect("Registered challenge algorithm");
  let challenge = PublicChallengeInfo {
    url: challenge_url(&snapshot.config.base_path, &issued.token),
    embedded,
    verified,
    retry_after,
    step: issued.claims.step + 1,
    steps: issued.claims.steps.len(),
    method: if hook.is_some() { "hook" } else { "pow" }.into(),
    hook,
    token: issued.token.clone(),
    algorithm: match pow.map_or(rilgate_protocol::PowAlgorithm::Fast, |p| p.algorithm) {
      rilgate_protocol::PowAlgorithm::Fast => "fast",
      rilgate_protocol::PowAlgorithm::Hashwx => "hashwx",
      rilgate_protocol::PowAlgorithm::RandomX => "randomx",
      rilgate_protocol::PowAlgorithm::Refresh => "refresh",
    }
    .into(),
    difficulty: pow.map(|p| p.difficulty),
    expires_at: Some(issued.claims.expires_at),
    expires_in: Some(issued.claims.expires_at.saturating_sub(now).max(0) as u64),
    solver_module_url: snapshot.asset_url(&solver_module_path),
    honeypot_url: honeypot_url(state, &snapshot.config.base_path, client_ip),
    ..Default::default()
  };
  // The page runs later steps in place, so it allows the sources of every hook in its step list.
  let hook_csp = state
    .hooks
    .set
    .csp(issued.claims.steps.iter().filter_map(|step| match step {
      rilgate_protocol::ChallengeStep::Hook(hook) => Some(hook.name.as_str()),
      _ => None,
    }));
  let render = |snapshot: &rilgate_web::runtime::snapshot::WebSnapshot| {
    if json {
      snapshot
        .render_challenge_json(&challenge, &locale)
        .map(|html| (html, None))
    } else {
      snapshot.render_challenge_with_policy(&challenge, &locale, open_graph, &hook_csp)
    }
  };
  let (html, policy) = render(&snapshot).unwrap_or_else(|error| {
    tracing::error!(error = %format!("{error:#}"), "Web page rendering failed");
    render(&state.web.fallback()).expect("Validated embedded challenge template")
  });
  (html, locale, policy)
}

/// Returns a signed hidden link for the resolved client network.
fn honeypot_url(state: &AppState, prefix: &str, client_ip: Option<std::net::IpAddr>) -> String {
  if state.policy_services.load().honeypot.is_none() {
    return String::new();
  }
  crate::runtime::honeypot::issue_trap(state, client_ip)
    .map(|segment| format!("{prefix}/trap/{segment}"))
    .unwrap_or_default()
}

pub(crate) fn challenge_url(prefix: &str, token: &str) -> String {
  let query = url::form_urlencoded::Serializer::new(String::new())
    .append_pair("presentation_token", token)
    .finish();
  format!("{prefix}/challenge?{query}")
}

pub(crate) fn challenge_page(
  state: &AppState,
  headers: &HeaderMap,
  uri: &Uri,
  head: bool,
  client_ip: Option<std::net::IpAddr>,
  binding: &rilgate_challenge::authorization::binding::BindingInput<'_>,
) -> Result<crate::transport::response::Response, crate::transport::errors::ApiError> {
  use crate::transport::errors::ApiError;
  let token = presentation_token(uri)
    .ok_or_else(|| ApiError::InvalidRequest("Missing or oversized presentation_token".into()))?;
  let host = request_host(headers, uri);
  let claims = state
    .pow
    .verify_presentation(&token, &host)
    .map_err(ApiError::proof)?;
  // The frame URL keeps the steps of its first presentation. Presenting them again lets a reload
  // receive the fallback for unavailable RandomX work or hooks, as the protected path would.
  let presented = crate::proxy::gate::presented_steps(state, &claims.steps);
  // A visitor can already hold these steps, from another tab or a fallback grant; the page then
  // reports the verification without asking for a new proof.
  let grants = crate::proxy::gate::cookie_grants(state, headers, &host, binding, uri.path());
  let verified = rilgate_challenge::authorization::steps::first_unsatisfied(
    &claims.steps,
    &presented,
    &grants,
    &state.until_expiry,
  )
  .is_none();
  let issued = if !verified && presented != claims.steps {
    state
      .pow
      .issue_presentation(
        claims.host.clone(),
        claims.path.clone(),
        claims.rule.clone(),
        claims.weight,
        presented,
        claims.step,
      )
      .map_err(ApiError::Internal)?
  } else {
    rilgate_challenge::IssuedToken { token, claims }
  };
  let (html, locale, policy) = render_challenge_page(
    state,
    issued,
    headers,
    uri,
    false,
    true,
    verified,
    None,
    &[],
    client_ip,
  );
  Ok(frame_response(crate::proxy::gate::page_response(
    http::StatusCode::OK,
    html,
    locale,
    head,
    policy,
  )))
}

/// Answers a challenge frame over the proof API quota with the challenge page in its limited
/// state, which reports that state to the embedding page and loads again after `seconds`. A
/// client that asks for JSON, or a request without a valid presentation token, gets `None` and
/// the JSON error.
pub(crate) fn challenge_page_rate_limited(
  state: &AppState,
  headers: &HeaderMap,
  uri: &Uri,
  seconds: u64,
  head: bool,
  client_ip: Option<std::net::IpAddr>,
) -> Option<crate::transport::response::Response> {
  if crate::web::negotiation::wants_json(&state.cfg.web.responses, headers, uri.path()) {
    return None;
  }
  let token = presentation_token(uri)?;
  let claims = state
    .pow
    .verify_presentation(&token, &request_host(headers, uri))
    .ok()?;
  let (html, locale, policy) = render_challenge_page(
    state,
    rilgate_challenge::IssuedToken { token, claims },
    headers,
    uri,
    false,
    true,
    false,
    Some(seconds),
    &[],
    client_ip,
  );
  let mut out = frame_response(crate::proxy::gate::page_response(
    http::StatusCode::TOO_MANY_REQUESTS,
    html,
    locale,
    head,
    policy,
  ));
  out
    .headers_mut()
    .insert(http::header::RETRY_AFTER, HeaderValue::from(seconds));
  Some(out)
}

fn presentation_token(uri: &Uri) -> Option<String> {
  uri
    .query()
    .and_then(|query| {
      url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == "presentation_token")
        .map(|(_, value)| value.into_owned())
    })
    .filter(|token| token.len() <= rilgate_crypto::token::MAX_TOKEN_BYTES)
}

/// Adds the headers that keep a challenge page to frames of its own origin.
fn frame_response(
  mut out: crate::transport::response::Response,
) -> crate::transport::response::Response {
  if !out.headers().contains_key("content-security-policy") {
    out.headers_mut().insert(
      "content-security-policy",
      HeaderValue::from_static("frame-ancestors 'self'"),
    );
  }
  out
    .headers_mut()
    .insert("x-frame-options", HeaderValue::from_static("SAMEORIGIN"));
  out
    .headers_mut()
    .insert("referrer-policy", HeaderValue::from_static("no-referrer"));
  out
}

pub(crate) fn negotiate_locale(
  snapshot: &rilgate_web::runtime::snapshot::WebSnapshot,
  headers: &HeaderMap,
  uri: &Uri,
) -> String {
  let explicit = uri.query().and_then(query_language);
  let cookie =
    crate::auth::cookies::cookie_value(headers, &snapshot.config.i18n.language_cookie_name);
  snapshot.supported.negotiate(
    explicit.as_deref(),
    cookie,
    headers
      .get("accept-language")
      .and_then(|value| value.to_str().ok()),
  )
}

pub fn render_page(
  state: &AppState,
  template: &str,
  token: &str,
  algorithm: &str,
  headers: &HeaderMap,
  uri: &Uri,
) -> (String, String, Option<String>) {
  use rilgate_web::templates::context::{PageInfo, PublicChallengeInfo, TemplateContext};
  let snapshot = state.web.current();
  let locale = negotiate_locale(&snapshot, headers, uri);
  let title_key = match template {
    "pages/denied.html.jinja" | "pages/denied.json.jinja" => "denied.title",
    "pages/error.html.jinja" => "error.title",
    _ => "challenge.title",
  };
  let title = snapshot
    .translations
    .translate(&locale, title_key, &Default::default())
    .unwrap_or_else(|_| title_key.into());
  let presentation = (!token.is_empty())
    .then(|| {
      state
        .pow
        .verify_presentation(token, &request_host(headers, uri))
        .ok()
    })
    .flatten();
  let description_key = match template {
    "pages/denied.html.jinja" | "pages/denied.json.jinja" => "denied.description",
    "pages/error.html.jinja" => "error.description",
    _ => "challenge.description",
  };
  let description = snapshot
    .translations
    .translate(&locale, description_key, &Default::default())
    .unwrap_or_else(|_| description_key.into());
  let solver_module_path = algorithm
    .parse()
    .ok()
    .and_then(|algorithm| solver_module_path(state, algorithm).ok())
    .unwrap_or_default();
  let public = TemplateContext {
    rilgate: snapshot.public.clone(),
    page: PageInfo {
      title,
      description,
      open_graph: Vec::new(),
    },
    challenge: PublicChallengeInfo {
      token: token.into(),
      algorithm: algorithm.into(),
      difficulty: presentation
        .as_ref()
        .and_then(|claims| claims.presented_pow().ok().map(|p| p.difficulty)),
      expires_at: presentation.as_ref().map(|claims| claims.expires_at),
      expires_in: presentation.as_ref().map(|claims| {
        let now = std::time::SystemTime::now()
          .duration_since(std::time::UNIX_EPOCH)
          .unwrap_or_default()
          .as_secs() as i64;
        claims.expires_at.saturating_sub(now).max(0) as u64
      }),
      solver_module_url: snapshot.asset_url(&solver_module_path),
      ..Default::default()
    },
  };
  let render = |snapshot: &rilgate_web::runtime::snapshot::WebSnapshot| {
    snapshot.render(template, &public, &locale).map(|html| {
      let policy = if template.ends_with(".html.jinja") {
        snapshot.page_policy(&html, &Default::default())
      } else {
        None
      };
      (html, policy)
    })
  };
  let (html, policy) = render(&snapshot).unwrap_or_else(|error| {
    tracing::error!(error = %format!("{error:#}"), "Web page rendering failed");
    render(&state.web.fallback()).expect("Validated embedded page template")
  });
  (html, locale, policy)
}

/// Renders the page whose meta refresh opens the refresh URL after `seconds`.
pub fn render_refresh_page(
  state: &AppState,
  client_ip: Option<std::net::IpAddr>,
  token: &str,
  seconds: u64,
  headers: &HeaderMap,
  uri: &Uri,
) -> (String, String, Option<String>) {
  use rilgate_web::templates::context::{PageInfo, PublicChallengeInfo, TemplateContext};
  let snapshot = state.web.current();
  let locale = negotiate_locale(&snapshot, headers, uri);
  let translate = |key: &str| {
    snapshot
      .translations
      .translate(&locale, key, &Default::default())
      .unwrap_or_else(|_| key.into())
  };
  let query = url::form_urlencoded::Serializer::new(String::new())
    .append_pair("presentation_token", token)
    .finish();
  let public = TemplateContext {
    rilgate: snapshot.public.clone(),
    page: PageInfo {
      title: translate("refresh.title"),
      description: translate("refresh.description"),
      open_graph: Vec::new(),
    },
    challenge: PublicChallengeInfo {
      url: format!("{}/api/refresh?{query}", snapshot.config.base_path),
      algorithm: "refresh".into(),
      difficulty: Some(seconds),
      honeypot_url: honeypot_url(state, &snapshot.config.base_path, client_ip),
      ..Default::default()
    },
  };
  let template = "pages/refresh.html.jinja";
  let render = |snapshot: &rilgate_web::runtime::snapshot::WebSnapshot| {
    snapshot.render(template, &public, &locale).map(|html| {
      let policy = if template.ends_with(".html.jinja") {
        snapshot.page_policy(&html, &Default::default())
      } else {
        None
      };
      (html, policy)
    })
  };
  let (html, policy) = render(&snapshot).unwrap_or_else(|error| {
    tracing::error!(error = %format!("{error:#}"), "Web page rendering failed");
    render(&state.web.fallback()).expect("Validated embedded page template")
  });
  (html, locale, policy)
}

/// Reads the `lang` query parameter from a request URI.
///
/// The query is decoded as a form rather than by parsing the URI, because
/// rendering a page needs this one parameter and not a URL.
fn query_language(query: &str) -> Option<String> {
  url::form_urlencoded::parse(query.as_bytes())
    .find(|(name, _)| name == "lang")
    .map(|(_, value)| value.into_owned())
    .filter(|value| !value.is_empty())
}

pub(crate) fn solver_module_path(
  state: &AppState,
  algorithm: rilgate_protocol::PowAlgorithm,
) -> anyhow::Result<String> {
  let descriptor = state.pow.algorithm_descriptor(algorithm)?;
  Ok(descriptor.solver_module_path)
}

pub(crate) fn public_hook(
  state: &AppState,
  presentation: &rilgate_challenge::challenge::Presentation,
  token: &str,
  locale: &str,
) -> anyhow::Result<serde_json::Value> {
  let rilgate_protocol::ChallengeStep::Hook(hook) = presentation.presented() else {
    anyhow::bail!("Presentation step is not a challenge hook");
  };
  let scheme = if matches!(state.cfg.env, rilgate_config::Environment::Development) {
    "http"
  } else {
    "https"
  };
  let callback = format!(
    "{scheme}://{}{}{}",
    presentation.host, state.cfg.web.base_path, "/api/hook/callback"
  );
  state.hooks.set.public(
    &hook.name,
    &rilgate_challenge_hooks::BrowserValues {
      challenge_id: presentation.challenge_id.as_deref().unwrap_or_default(),
      host: &presentation.host,
      locale,
      state: token,
      callback: &callback,
    },
  )
}
