use crate::{
  proof::handlers,
  proxy::gate::{GateRequest, gate_with_client, page_response},
  runtime::state::AppState,
  transport::{
    errors::ApiError,
    headers::NO_STORE,
    path::policy_path,
    response::{Response, json, response},
    routes::Endpoint,
    stream::DownstreamStream,
  },
  web::{assets, pages::render_page},
};
use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use http::{
  HeaderMap, Method, StatusCode,
  header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, HOST},
};
use http_body::Body as _;
use http_body_util::BodyExt;
use pingora::{
  Error, ErrorType,
  apps::{HttpServerApp, HttpServerOptions, ReusedHttpStream, ServerApp},
  protocols::{GetSocketDigest, SocketDigest, l4::stream::Stream},
  proxy::{FailToProxy, HttpProxy, ProxyHttp, Session, http_proxy},
  server::{ShutdownWatch, configuration::ServerConf},
  upstreams::peer::HttpPeer,
};
use rilgate_challenge::authorization::binding::BindingInput;
use std::{
  sync::Arc,
  time::{Duration, Instant},
};
use tokio::{
  io::{AsyncReadExt, AsyncWriteExt},
  net::TcpListener,
  sync::watch,
  task::JoinSet,
};

const SHUTDOWN_DRAIN: Duration = Duration::from_secs(30);
const WEBSOCKET_WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const WEBSOCKET_BUFFER_BYTES: usize = 16 * 1024;
const WEBSOCKET_MAX_MESSAGE_BYTES: usize = 4096;
const WEBSOCKET_RELAY_CHUNK_BYTES: usize = 8192;
const MAX_JSON_BODY_BYTES: usize = 16 * 1024;

#[derive(Clone)]
pub struct Gateway {
  proxy: Arc<GatewayHttpProxy>,
  operations_proxy: Arc<GatewayHttpProxy>,
  state: AppState,
  client_connections: Arc<super::connections::Connections>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum ListenerRole {
  Public,
  Operations,
}
struct Handler {
  state: AppState,
  client_connections: Arc<super::connections::Connections>,
  role: ListenerRole,
  reload: Option<Arc<dyn crate::runtime::reload::ReloadControl>>,
}
struct GatewayHttpProxy {
  proxy: Arc<HttpProxy<Handler>>,
}

#[async_trait]
impl HttpServerApp for GatewayHttpProxy {
  async fn process_new_http(
    self: &Arc<Self>,
    mut session: pingora::protocols::http::ServerSession,
    shutdown: &ShutdownWatch,
  ) -> Option<ReusedHttpStream> {
    // The connection watchdog owns header and idle deadlines across protocol negotiation and reuse.
    if session.get_keepalive().is_some() {
      session.set_keepalive(Some(0));
    }
    self.proxy.process_new_http(session, shutdown).await
  }

  fn server_options(&self) -> Option<&HttpServerOptions> {
    self.proxy.server_options()
  }

  fn h2_options(&self) -> Option<pingora::protocols::http::v2::server::H2Options> {
    self.proxy.h2_options()
  }

  async fn http_cleanup(&self) {
    self.proxy.http_cleanup().await;
  }
}

pub struct RequestContext {
  id: http::HeaderValue,
  policy_path: String,
  client_ip: Option<std::net::IpAddr>,
  started: Instant,
  uploaded: usize,
  connect_attempts: usize,
  addresses: usize,
  upstream: Option<http::Uri>,
  failure: Option<StatusCode>,
  permit: Option<tokio::sync::OwnedSemaphorePermit>,
  connection: Option<Arc<super::connections::Connection>>,
}
impl Drop for RequestContext {
  fn drop(&mut self) {
    if let Some(connection) = self.connection.take() {
      connection.finish_request(self.client_ip);
    }
  }
}

impl Gateway {
  pub fn new(state: AppState) -> Self {
    Self::with_reload(state, None)
  }

  fn with_reload(
    state: AppState,
    reload: Option<Arc<dyn crate::runtime::reload::ReloadControl>>,
  ) -> Self {
    // Share the existing Tokio timer wheel rather than register HTTP deadlines with a second clock.
    pingora::prelude::fast_timeout::set_fast_timeout_to_tokio_threshold(Some(Duration::ZERO));
    let conf = Arc::new(ServerConf {
      max_retries: 16,
      // The idle upstream pool matches the downstream connection limit. A smaller pool closes
      // surplus upstream connections after each request and fills ephemeral ports with TIME_WAIT.
      upstream_keepalive_pool_size: state.cfg.server.max_connections,
      ..Default::default()
    });
    let client_connections = super::connections::Connections::new(
      state.cfg.server.max_connections_per_client,
      state.cfg.pow.rate_limit.client_ipv6_prefix,
      state.cfg.server.header_timeout,
      state.cfg.server.idle_timeout,
    );
    let build_proxy = |role| {
      let mut proxy = http_proxy(
        &conf,
        Handler {
          state: state.clone(),
          client_connections: client_connections.clone(),
          role,
          reload: reload.clone(),
        },
      );
      let mut options = HttpServerOptions::default();
      options.h2c = true;
      options.keepalive_request_limit = Some(1000);
      options.h2_idle_timeout = Some(state.cfg.server.idle_timeout);
      proxy.server_options = Some(options);
      let mut h2 = pingora::protocols::http::v2::server::default_h2_options();
      h2.max_concurrent_streams(state.cfg.server.h2_max_streams);
      proxy.h2_options = Some(h2);
      Arc::new(GatewayHttpProxy {
        proxy: Arc::new(proxy),
      })
    };
    Self {
      proxy: build_proxy(ListenerRole::Public),
      operations_proxy: build_proxy(ListenerRole::Operations),
      client_connections,
      state,
    }
  }
  pub fn set_reload_control(self, control: Arc<dyn crate::runtime::reload::ReloadControl>) -> Self {
    Self::with_reload(self.state, Some(control))
  }

  /// A handle that replaces the policy while the gateway runs.
  pub fn policy_handle(&self) -> crate::runtime::policy::PolicyHandle {
    crate::runtime::policy::PolicyHandle {
      pow: self.state.pow.clone(),
      services: self.state.policy_services.clone(),
      open_graph: self.state.open_graph.clone(),
    }
  }

  pub async fn serve(
    self,
    mut listeners: Vec<TcpListener>,
    operations_listeners: Vec<TcpListener>,
    shutdown: impl std::future::Future<Output = ()>,
  ) -> anyhow::Result<()> {
    let public_count = listeners.len();
    listeners.extend(operations_listeners);
    let (stop, stopped) = watch::channel(false);
    let mut connections = JoinSet::new();
    tokio::pin!(shutdown);
    let mut first = 0;
    let outcome = loop {
      tokio::select! {
        _ = &mut shutdown => break Ok(()),
        accepted = accept_any(&listeners, &mut first) => {
          let (index, (socket, peer)) = match accepted { Ok(pair) => pair, Err(error) => break Err(error.into()) };
          let permit = match self.state.connections.clone().try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
              self.state.metrics.connection_rejections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
              drop(socket);
              continue;
            }
          };
          let trusted = super::client_ip::trusted_peer(Some(peer.ip()), &self.state.cfg.server);
          let local = match socket.local_addr() { Ok(local) => local, Err(error) => break Err(error.into()) };
          let Some(connection) = self.client_connections.accept(local, peer, trusted) else {
            self.state.metrics.connection_rejections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            drop(socket);
            continue;
          };
          if let Err(error) = socket.set_nodelay(true) { break Err(error.into()); }
          #[cfg(unix)]
          let digest = { use std::os::fd::AsRawFd; SocketDigest::from_raw_fd(socket.as_raw_fd()) };
          #[cfg(windows)]
          let digest = { use std::os::windows::io::AsRawSocket; SocketDigest::from_raw_socket(socket.as_raw_socket()) };
          let mut stream = Stream::from(socket);
          stream.set_socket_digest(digest);
          let stream = DownstreamStream::with_connection(stream, connection.clone());
          let proxy = if index < public_count { self.proxy.clone() } else { self.operations_proxy.clone() };
          let stopped = stopped.clone();
          connections.spawn(async move {
            let _permit = permit;
            tokio::select! {
              _ = proxy.process_new(Box::new(stream), &stopped) => {},
              _ = connection.expired() => {},
            }
          });
        }
        Some(result) = connections.join_next(), if !connections.is_empty() => {
          if let Err(error) = result { tracing::warn!(%error, "HTTP connection task failed"); }
        }
      }
    };
    drop(listeners);
    tracing::info!(
      connections = connections.len(),
      "Listeners closed, draining open connections"
    );
    self.state.shutdown.cancel();
    let _ = stop.send(true);
    self.proxy.cleanup().await;
    self.operations_proxy.cleanup().await;
    if tokio::time::timeout(SHUTDOWN_DRAIN, async {
      while connections.join_next().await.is_some() {}
    })
    .await
    .is_err()
    {
      tracing::warn!(
        connections = connections.len(),
        drain_seconds = SHUTDOWN_DRAIN.as_secs(),
        "Connection drain timed out, closing open connections"
      );
      connections.abort_all();
      while connections.join_next().await.is_some() {}
    }
    outcome
  }
}

/// Accepts from whichever listener is ready first. The starting listener rotates per call so a
/// busy listener cannot starve the others.
async fn accept_any(
  listeners: &[TcpListener],
  first: &mut usize,
) -> std::io::Result<(usize, (tokio::net::TcpStream, std::net::SocketAddr))> {
  std::future::poll_fn(|cx| {
    let count = listeners.len();
    for offset in 0..count {
      let index = (*first + offset) % count;
      if let std::task::Poll::Ready(accepted) = listeners[index].poll_accept(cx) {
        *first = (index + 1) % count;
        return std::task::Poll::Ready(accepted.map(|pair| (index, pair)));
      }
    }
    std::task::Poll::Pending
  })
  .await
}
fn failure(status: StatusCode, message: &str) -> Box<Error> {
  Error::explain(ErrorType::HTTPStatus(status.as_u16()), message.to_owned())
}
fn new_request_id() -> http::HeaderValue {
  thread_local! {
    static CONTEXT: uuid::ContextV7 = const { uuid::ContextV7::new() };
  }
  // Independent counters preserve UUIDv7 ordering within each worker without a shared lock.
  let id = CONTEXT.with(|context| uuid::Uuid::new_v7(uuid::Timestamp::now(context)));
  let mut buffer = [0; 36];
  http::HeaderValue::from_bytes(id.hyphenated().encode_lower(&mut buffer).as_bytes())
    .expect("valid UUID")
}
fn is_safe_request_id(value: &[u8]) -> bool {
  (1..=128).contains(&value.len())
    && value
      .iter()
      .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}
/// Rebuilds each `Cookie` header without the named cookie and drops headers left empty.
fn remove_cookie(request: &mut pingora::http::RequestHeader, name: &str) -> pingora::Result<()> {
  let kept: Vec<http::HeaderValue> = request
    .headers
    .get_all(http::header::COOKIE)
    .iter()
    .filter_map(|header| {
      let pairs: Vec<&[u8]> = header
        .as_bytes()
        .split(|byte| *byte == b';')
        .map(<[u8]>::trim_ascii)
        .filter(|pair| !pair.is_empty())
        .filter(|pair| {
          let cookie = pair.split(|byte| *byte == b'=').next().unwrap_or_default();
          cookie.trim_ascii() != name.as_bytes()
        })
        .collect();
      (!pairs.is_empty())
        .then(|| http::HeaderValue::from_bytes(&pairs.join(&b"; "[..])).ok())
        .flatten()
    })
    .collect();
  request.remove_header(&http::header::COOKIE);
  for value in kept {
    request.append_header(http::header::COOKIE, value)?;
  }
  Ok(())
}
fn client_address_value(name: &http::HeaderName, ip: std::net::IpAddr) -> String {
  match (name.as_str(), ip) {
    ("forwarded", std::net::IpAddr::V6(ip)) => format!("for=\"[{ip}]\""),
    ("forwarded", ip) => format!("for={ip}"),
    (_, ip) => ip.to_string(),
  }
}
async fn send(session: &mut Session, out: Response, ctx: &RequestContext) -> pingora::Result<()> {
  DownstreamStream::set_coalescing(session.stream(), true);
  let result = write_local(session, out, ctx).await;
  DownstreamStream::set_coalescing(session.stream(), false);
  result
}
async fn write_local(
  session: &mut Session,
  out: Response,
  ctx: &RequestContext,
) -> pingora::Result<()> {
  let (mut parts, mut body) = out.into_parts();
  parts.headers.insert("x-request-id", ctx.id.clone());
  parts.headers.insert(
    "x-content-type-options",
    http::HeaderValue::from_static("nosniff"),
  );
  if !parts.headers.contains_key(CONTENT_LENGTH)
    && parts.status != StatusCode::NOT_MODIFIED
    && let Some(size) = body.size_hint().exact()
  {
    parts.headers.insert(CONTENT_LENGTH, size.into());
  }
  // Local responses do not consume untrusted uploads merely to reuse a connection.
  if !session.is_body_done() {
    session.set_keepalive(None);
  }
  let header = pingora::http::ResponseHeader::from(parts);
  session
    .write_response_header(Box::new(header), false)
    .await?;
  if session.req_header().method != Method::HEAD {
    while let Some(frame) = body.frame().await {
      let frame = frame.map_err(|error| {
        Error::because(ErrorType::WriteError, "Local response body failed", error)
      })?;
      if let Ok(bytes) = frame.into_data() {
        session.write_response_body(Some(bytes), false).await?;
      }
    }
  }
  session.write_response_body(None, true).await
}
async fn read_json<T: serde::de::DeserializeOwned>(
  session: &mut Session,
) -> Result<T, Box<Response>> {
  let media = session
    .req_header()
    .headers
    .get(CONTENT_TYPE)
    .and_then(|v| v.to_str().ok())
    .unwrap_or_default()
    .split(';')
    .next()
    .unwrap_or_default()
    .trim();
  if media != "application/json" && !(media.starts_with("application/") && media.ends_with("+json"))
  {
    return Err(Box::new(response(
      StatusCode::UNSUPPORTED_MEDIA_TYPE,
      "Expected application/json",
    )));
  }
  if session
    .req_header()
    .headers
    .get(CONTENT_LENGTH)
    .and_then(|v| v.to_str().ok())
    .and_then(|v| v.parse::<usize>().ok())
    .is_some_and(|n| n > MAX_JSON_BODY_BYTES)
  {
    return Err(Box::new(ApiError::PayloadTooLarge.into_response()));
  }
  let mut bytes = BytesMut::new();
  loop {
    match session.read_request_body().await {
      Ok(Some(chunk)) if bytes.len().saturating_add(chunk.len()) <= MAX_JSON_BODY_BYTES => {
        bytes.extend_from_slice(&chunk)
      }
      Ok(Some(_)) => return Err(Box::new(ApiError::PayloadTooLarge.into_response())),
      Ok(None) => break,
      Err(_) => {
        return Err(Box::new(
          ApiError::InvalidRequest("Unable to read request body".into()).into_response(),
        ));
      }
    }
  }
  serde_json::from_slice(&bytes).map_err(|error| {
    Box::new(response(
      if error.is_data() {
        StatusCode::UNPROCESSABLE_ENTITY
      } else {
        StatusCode::BAD_REQUEST
      },
      error.to_string(),
    ))
  })
}
impl Handler {
  async fn reload(&self, headers: &HeaderMap, method: &Method) -> Response {
    if headers.contains_key(http::header::ORIGIN) {
      return response(StatusCode::FORBIDDEN, "");
    }
    if !Endpoint::Reload.accepts(method) {
      let mut out = response(StatusCode::METHOD_NOT_ALLOWED, "");
      out
        .headers_mut()
        .insert(http::header::ALLOW, Endpoint::Reload.allow());
      return out;
    }
    use crate::runtime::reload::ReloadOutcome;
    let result = match &self.reload {
      Some(control) => control.reload().await,
      None => Err(anyhow::anyhow!("Reload control is unavailable")),
    };
    let (status, body) = match result {
      Ok(ReloadOutcome::Reloaded) => (StatusCode::OK, serde_json::json!({"status":"reloaded"})),
      Ok(ReloadOutcome::Unchanged) => (StatusCode::OK, serde_json::json!({"status":"unchanged"})),
      Ok(ReloadOutcome::RestartRequired { sections }) => (
        StatusCode::CONFLICT,
        serde_json::json!({"status":"restart_required", "sections":sections}),
      ),
      Err(error) => (
        StatusCode::INTERNAL_SERVER_ERROR,
        serde_json::json!({"status":"failed", "error":format!("{error:#}")}),
      ),
    };
    json(status, &body)
  }
  /// The endpoint path of a request below the listener's base path: `site.base_path` on
  /// public listeners and `server.operations.base_path` on operations listeners.
  fn local_path(&self, path: &str) -> Option<String> {
    let prefix = match self.role {
      ListenerRole::Public => &self.state.cfg.web.base_path,
      ListenerRole::Operations => &self.state.cfg.server.operations_base_path,
    };
    path
      .strip_prefix(prefix.as_str())
      .filter(|suffix| suffix.is_empty() || suffix.starts_with('/'))
      .map(str::to_owned)
  }
  async fn local(
    &self,
    session: &mut Session,
    ctx: &mut RequestContext,
    path: &str,
    resolved_client_ip: Result<Option<std::net::IpAddr>, &'static str>,
  ) -> pingora::Result<Option<Response>> {
    let headers = session.req_header().headers.clone();
    let uri = session.req_header().uri.clone();
    let method = session.req_header().method.clone();
    let endpoint = match self.role {
      ListenerRole::Public => Endpoint::from_public_path(path),
      ListenerRole::Operations => Endpoint::from_operations_path(path),
    };
    if endpoint == Some(Endpoint::Reload)
      && self.role == ListenerRole::Operations
      && self.state.cfg.server.operations_reload
    {
      return Ok(Some(self.reload(&headers, &method).await));
    }
    // A browser that opens a gateway API URL as a page goes back to the application, where
    // the gateway serves a challenge when one is needed. Token-bearing refresh and hook
    // callback URLs handle navigation with their signed protected path.
    if self.role == ListenerRole::Public
      && path.starts_with("/api/")
      && endpoint != Some(Endpoint::HookCallback)
      && (endpoint != Some(Endpoint::Refresh) || handlers::refresh_token(&uri).is_none())
      && crate::transport::context::is_navigation(&method, &headers)
    {
      let host = crate::transport::context::request_host(&headers, &uri);
      let target = crate::transport::context::navigation_return_path(
        &headers,
        &host,
        &self.state.cfg.web.base_path,
      );
      return Ok(Some(crate::transport::response::see_other(&target)));
    }
    let hidden = match endpoint {
      Some(Endpoint::Reload) => true,
      Some(_) => false,
      None => self.role == ListenerRole::Operations,
    };
    // API and operational responses describe live state, so no cache may store them.
    let uncacheable = self.role == ListenerRole::Operations || path.starts_with("/api/");
    if hidden {
      let mut out = response(StatusCode::NOT_FOUND, "");
      if uncacheable {
        out.headers_mut().insert(CACHE_CONTROL, NO_STORE);
      }
      return Ok(Some(out));
    }
    if endpoint == Some(Endpoint::Trap) {
      let ip = resolved_client_ip.ok().flatten();
      let cross_site = headers
        .get_all("sec-fetch-site")
        .iter()
        .any(|value| value.as_bytes().eq_ignore_ascii_case(b"cross-site"));
      if !cross_site
        && crate::runtime::honeypot::valid_trap(
          &self.state,
          path.strip_prefix("/trap/").unwrap_or_default(),
          ip,
        )
        && let Some(honeypot) = &self.state.policy_services.load().honeypot
      {
        honeypot.record_hit(ip);
        self
          .state
          .metrics
          .honeypot_hits
          .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
      }
      return Ok(Some(response(StatusCode::NOT_FOUND, "")));
    }
    let socket_peer = session
      .client_addr()
      .and_then(|address| address.as_inet())
      .map(|address| address.ip());
    let mut client_ip = None;
    if endpoint.is_some_and(Endpoint::is_proof) {
      let peer = match resolved_client_ip {
        Ok(peer) => peer,
        Err(message) => {
          let mut out = ApiError::InvalidRequest(message.into()).into_response();
          out.headers_mut().insert(CACHE_CONTROL, NO_STORE);
          return Ok(Some(out));
        }
      };
      client_ip = peer;
      if let Err(seconds) = self.state.limiter.check(peer) {
        let head = method == Method::HEAD;
        let page = match endpoint {
          Some(Endpoint::Refresh) => {
            handlers::refresh_rate_limited(&self.state, &headers, &uri, seconds, head, peer)
          }
          Some(Endpoint::ChallengePage) => crate::web::pages::challenge_page_rate_limited(
            &self.state,
            &headers,
            &uri,
            seconds,
            head,
            peer,
          ),
          _ => None,
        };
        let mut out = page.unwrap_or_else(|| ApiError::RateLimited(seconds).into_response());
        out.headers_mut().insert(CACHE_CONTROL, NO_STORE);
        return Ok(Some(out));
      }
    }
    let binding = BindingInput {
      client_ip,
      headers: &headers,
      trusted_peer: crate::transport::client_ip::trusted_peer(socket_peer, &self.state.cfg.server),
    };
    let endpoint = endpoint.filter(|endpoint| {
      *endpoint != Endpoint::Metrics || self.state.cfg.server.operations_metrics
    });
    let mut out = match endpoint {
      None => response(StatusCode::NOT_FOUND, ""),
      Some(endpoint) if !endpoint.accepts(&method) => {
        let mut out = response(StatusCode::METHOD_NOT_ALLOWED, "");
        out
          .headers_mut()
          .insert(http::header::ALLOW, endpoint.allow());
        out
      }
      Some(endpoint) => {
        let result: Result<Response, ApiError> = match endpoint {
          Endpoint::ChallengePage => crate::web::pages::challenge_page(
            &self.state,
            &headers,
            &uri,
            method == Method::HEAD,
            client_ip,
            &binding,
          ),
          Endpoint::ClientConfig => Ok(handlers::client_config(&self.state)),
          Endpoint::Live => Ok(json(StatusCode::OK, &serde_json::json!({"status": "ok"}))),
          Endpoint::Ready => Ok(crate::observability::readiness::service::check(&self.state).await),
          Endpoint::Metrics => Ok(crate::observability::metrics::service::exposition(
            &self.state,
          )),
          Endpoint::Health => Ok(json(
            StatusCode::OK,
            &crate::observability::health::service::status(
              self.state.web.diagnostics(),
              self.state.pool.failures(),
            ),
          )),
          Endpoint::Challenge => match read_json(session).await {
            Ok(value) => handlers::challenge(&self.state, &headers, &uri, value).await,
            Err(out) => Ok(*out),
          },
          Endpoint::HookVerify => match read_json(session).await {
            Ok(value) => {
              crate::proof::hooks::verify(&self.state, &headers, &uri, value, &binding).await
            }
            Err(out) => Ok(*out),
          },
          Endpoint::HookCallback => {
            crate::proof::hooks::callback(&self.state, &headers, &uri, &binding).await
          }
          Endpoint::Verify => match read_json(session).await {
            Ok(value) => handlers::verify(&self.state, &headers, &uri, value, &binding).await,
            Err(out) => Ok(*out),
          },
          Endpoint::Exchange => match read_json(session).await {
            Ok(value) => handlers::exchange(&self.state, &headers, &uri, value, &binding),
            Err(out) => Ok(*out),
          },
          Endpoint::Session => Ok(handlers::session(&self.state, &headers, &uri, &binding)),
          Endpoint::Refresh => handlers::refresh(
            &self.state,
            &headers,
            &uri,
            &binding,
            method == Method::HEAD,
          ),
          Endpoint::WebSocket => match self.websocket(session, ctx).await {
            Ok(()) => return Ok(None),
            Err(error) => Err(error),
          },
          Endpoint::Static => {
            let raw = path.strip_prefix("/static/").unwrap_or_default();
            match percent_encoding::percent_decode_str(raw).decode_utf8() {
              Ok(path) => assets::static_asset(&self.state, &path, &headers, &method),
              Err(_) => Ok(response(StatusCode::BAD_REQUEST, "Invalid asset path")),
            }
          }
          Endpoint::Reload | Endpoint::Trap => Ok(response(StatusCode::NOT_FOUND, "")),
        };
        result.unwrap_or_else(ApiError::into_response)
      }
    };
    if uncacheable {
      out.headers_mut().insert(CACHE_CONTROL, NO_STORE);
    }
    Ok(Some(out))
  }
  async fn websocket(&self, session: &mut Session, ctx: &RequestContext) -> Result<(), ApiError> {
    let header = session.req_header();
    let mut request = http::Request::builder()
      .method(header.method.clone())
      .uri(header.uri.clone())
      .version(header.version)
      .body(())
      .unwrap();
    *request.headers_mut() = header.headers.clone();
    let handshake = tokio_tungstenite::tungstenite::handshake::server::create_response(&request)
      .map_err(|error| ApiError::InvalidRequest(error.to_string()))?;
    let presentation = handlers::websocket_admission(&self.state, &header.headers, &header.uri)?;
    let client = ctx
      .client_ip
      .ok_or_else(|| ApiError::InvalidRequest("Missing client address".into()))?;
    let sessions = &self.state.cfg.pow.stratum_pool;
    // A client network leaves one shared slot available when capacity permits.
    let client_limit = sessions
      .max_sessions_per_client
      .min(sessions.max_sessions.saturating_sub(1).max(1));
    let _client_slot = self
      .state
      .websocket_sessions
      .acquire(
        client,
        self.state.cfg.pow.rate_limit.client_ipv6_prefix,
        client_limit,
      )
      .ok_or_else(|| {
        ApiError::ServiceUnavailable("Client WebSocket session limit reached".into())
      })?;
    let _slot = self.state.pool.acquire_slot().map_err(ApiError::proof)?;
    let (mut parts, _) = handshake.into_parts();
    parts.headers.insert("x-request-id", ctx.id.clone());
    parts.headers.insert(
      "x-content-type-options",
      http::HeaderValue::from_static("nosniff"),
    );
    parts.headers.insert(CACHE_CONTROL, NO_STORE);
    session
      .write_response_header(Box::new(parts.into()), false)
      .await
      .map_err(|error| ApiError::Internal(anyhow::anyhow!(error)))?;
    session.set_read_timeout(None);
    session.set_write_timeout(Some(WEBSOCKET_WRITE_TIMEOUT));
    let (socket, mut bridge) = tokio::io::duplex(WEBSOCKET_BUFFER_BYTES);
    let socket = tokio_tungstenite::WebSocketStream::from_raw_socket(
      socket,
      tokio_tungstenite::tungstenite::protocol::Role::Server,
      Some(
        tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
          .max_message_size(Some(WEBSOCKET_MAX_MESSAGE_BYTES))
          .max_frame_size(Some(WEBSOCKET_MAX_MESSAGE_BYTES)),
      ),
    )
    .await;
    let handle = crate::proof::websocket::handle(
      socket,
      self.state.clone(),
      presentation
        .presented_pow()
        .expect("Admitted RandomX presentation")
        .difficulty,
      presentation.host,
    );
    session.set_keepalive(None);
    let relay = async move {
      let mut bytes = [0u8; WEBSOCKET_RELAY_CHUNK_BYTES];
      loop {
        tokio::select! {
          chunk = session.read_request_body() => match chunk {
            Ok(Some(chunk)) => { tokio::time::timeout(WEBSOCKET_WRITE_TIMEOUT, bridge.write_all(&chunk)).await.map_err(|_| anyhow::anyhow!("WebSocket backpressure timeout"))??; }
            Ok(None) => break,
            Err(error) => return Err(anyhow::anyhow!(error)),
          },
          read = bridge.read(&mut bytes) => {
            let n = read?;
            if n == 0 { break; }
            session.write_response_body(Some(Bytes::copy_from_slice(&bytes[..n])), false).await.map_err(|error| anyhow::anyhow!(error))?;
          }
        }
      }
      Ok::<_, anyhow::Error>(())
    };
    tokio::select! {
      _ = self.state.shutdown.cancelled() => {},
      result = async { tokio::join!(handle, relay).1 } => { if let Err(error) = result { tracing::debug!(%error, "Proof WebSocket transport closed"); } },
    }
    Ok(())
  }
}

#[async_trait]
impl ProxyHttp for Handler {
  type CTX = RequestContext;
  fn new_ctx(&self) -> RequestContext {
    RequestContext {
      id: http::HeaderValue::from_static(""),
      policy_path: String::new(),
      client_ip: None,
      started: Instant::now(),
      uploaded: 0,
      connect_attempts: 0,
      addresses: 0,
      upstream: None,
      failure: None,
      permit: None,
      connection: None,
    }
  }
  async fn request_filter(
    &self,
    session: &mut Session,
    ctx: &mut RequestContext,
  ) -> pingora::Result<bool> {
    let peer = session
      .client_addr()
      .and_then(|address| address.as_inet())
      .map(|address| address.ip());
    let trusted_peer = crate::transport::client_ip::trusted_peer(peer, &self.state.cfg.server);
    ctx.id = session
      .req_header()
      .headers
      .get("x-request-id")
      .filter(|value| trusted_peer && is_safe_request_id(value.as_bytes()))
      .cloned()
      .unwrap_or_else(new_request_id);
    session
      .req_header_mut()
      .insert_header("x-request-id", ctx.id.clone())?;
    let resolved_client_ip = crate::transport::client_ip::client_ip(
      peer,
      &session.req_header().headers,
      &self.state.cfg.server,
    );
    ctx.client_ip = resolved_client_ip.as_ref().ok().copied().flatten();
    if let Some(connection) = session
      .client_addr()
      .and_then(|address| address.as_inet())
      .and_then(|peer| {
        session
          .server_addr()
          .and_then(|address| address.as_inet())
          .and_then(|local| self.client_connections.get(*local, *peer))
      })
    {
      connection.start_request();
      ctx.connection = Some(connection.clone());
      if let Some(ip) = ctx.client_ip
        && !connection.admit(ip)
      {
        self
          .state
          .metrics
          .connection_rejections
          .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        session.set_keepalive(None);
        send(
          session,
          response(
            StatusCode::SERVICE_UNAVAILABLE,
            "Client connection capacity exhausted",
          ),
          ctx,
        )
        .await?;
        return Ok(true);
      }
    }
    match self.state.requests.clone().try_acquire_owned() {
      Ok(permit) => ctx.permit = Some(permit),
      Err(_) => {
        self
          .state
          .metrics
          .request_rejections
          .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut out = response(
          StatusCode::SERVICE_UNAVAILABLE,
          "Gateway capacity exhausted",
        );
        out
          .headers_mut()
          .insert("retry-after", http::HeaderValue::from_static("1"));
        out.headers_mut().insert(CACHE_CONTROL, NO_STORE);
        send(session, out, ctx).await?;
        return Ok(true);
      }
    }
    let request_timeout = self.state.cfg.server.request_timeout;
    session.set_read_timeout(Some(request_timeout));
    session.set_write_timeout(Some(request_timeout));
    if session
      .req_header()
      .headers
      .contains_key(http::header::TRANSFER_ENCODING)
    {
      // The parser reconciles framing fields, so ambiguity must be checked against the original headers.
      let raw = session.as_ref().to_h1_raw();
      let has_length = raw.split(|byte| *byte == b'\n').skip(1).any(|line| {
        line
          .split(|byte| *byte == b':')
          .next()
          .is_some_and(|name| name.eq_ignore_ascii_case(b"content-length"))
      });
      if has_length {
        session.set_keepalive(None);
        send(
          session,
          ApiError::InvalidRequest("Conflicting request framing".into()).into_response(),
          ctx,
        )
        .await?;
        return Ok(true);
      }
    }
    if let Some(path) = self.local_path(session.req_header().uri.path()) {
      let out = if path == "/api/ws" {
        self.local(session, ctx, &path, resolved_client_ip).await?
      } else {
        match tokio::time::timeout(
          request_timeout,
          self.local(session, ctx, &path, resolved_client_ip),
        )
        .await
        {
          Ok(result) => result?,
          Err(_) => Some(response(StatusCode::REQUEST_TIMEOUT, "")),
        }
      };
      if let Some(out) = out {
        send(session, out, ctx).await?;
      }
      return Ok(true);
    }

    if self.role == ListenerRole::Operations {
      let mut out = response(StatusCode::NOT_FOUND, "");
      out.headers_mut().insert(CACHE_CONTROL, NO_STORE);
      send(session, out, ctx).await?;
      return Ok(true);
    }
    if session.req_header().uri.path().len() > crate::transport::path::MAX_REQUEST_PATH_BYTES {
      send(
        session,
        response(
          StatusCode::URI_TOO_LONG,
          "The request path is longer than 8 KiB.",
        ),
        ctx,
      )
      .await?;
      return Ok(true);
    }
    ctx.policy_path = match policy_path(session.req_header().uri.path()) {
      Ok(path) => path,
      Err(message) => {
        send(
          session,
          ApiError::InvalidRequest(message.into()).into_response(),
          ctx,
        )
        .await?;
        return Ok(true);
      }
    };
    ctx.upstream = match self.state.proxy.request_target(&session.req_header().uri) {
      Ok(url) => Some(url),
      Err(error) => {
        send(session, error.into_response(), ctx).await?;
        return Ok(true);
      }
    };
    let header = session.req_header();
    let client_ip = match resolved_client_ip {
      Ok(ip) => ip,
      Err(message) => {
        send(
          session,
          ApiError::InvalidRequest(message.into()).into_response(),
          ctx,
        )
        .await?;
        return Ok(true);
      }
    };
    match gate_with_client(
      &self.state,
      GateRequest {
        headers: &header.headers,
        uri: &header.uri,
        policy_path: &ctx.policy_path,
        method: &header.method,
        client_ip,
        trusted_peer,
        request_id: ctx.id.to_str().unwrap_or_default(),
      },
    )
    .await
    {
      Ok(Some(out)) => {
        send(session, out, ctx).await?;
        Ok(true)
      }
      Err(error) => {
        send(session, error.into_response(), ctx).await?;
        Ok(true)
      }
      Ok(None) => {
        if session
          .req_header()
          .headers
          .get(CONTENT_LENGTH)
          .and_then(|v| v.to_str().ok())
          .and_then(|v| v.parse::<usize>().ok())
          .is_some_and(|n| n > self.state.cfg.upstream.max_body_bytes)
        {
          send(session, ApiError::PayloadTooLarge.into_response(), ctx).await?;
          return Ok(true);
        }
        Ok(false)
      }
    }
  }
  async fn upstream_peer(
    &self,
    _: &mut Session,
    ctx: &mut RequestContext,
  ) -> pingora::Result<Box<HttpPeer>> {
    let remaining = self
      .state
      .cfg
      .server
      .request_timeout
      .checked_sub(ctx.started.elapsed())
      .ok_or_else(|| failure(StatusCode::REQUEST_TIMEOUT, "Request timed out"))?;
    let (peer, addresses) = self
      .state
      .proxy
      .peer(ctx.connect_attempts, remaining)
      .await?;
    ctx.connect_attempts += 1;
    ctx.addresses = addresses;
    Ok(peer)
  }
  fn fail_to_connect(
    &self,
    _: &mut Session,
    _: &HttpPeer,
    ctx: &mut RequestContext,
    mut error: Box<Error>,
  ) -> Box<Error> {
    // An alternate address is safe only before any HTTP request has been sent.
    error.set_retry(
      ctx.connect_attempts < ctx.addresses
        && ctx.started.elapsed() < self.state.cfg.server.request_timeout,
    );
    error
  }
  fn error_while_proxy(
    &self,
    _: &HttpPeer,
    _: &mut Session,
    mut error: Box<Error>,
    _: &mut RequestContext,
    _: bool,
  ) -> Box<Error> {
    error.set_retry(false);
    error
  }
  async fn upstream_request_filter(
    &self,
    session: &mut Session,
    request: &mut pingora::http::RequestHeader,
    ctx: &mut RequestContext,
  ) -> pingora::Result<()> {
    let peer = session
      .client_addr()
      .and_then(|address| address.as_inet())
      .map(|address| address.ip());
    let trusted = crate::transport::client_ip::trusted_peer(peer, &self.state.cfg.server);
    if !trusted {
      for name in [
        "x-original-url",
        "x-rewrite-url",
        "x-forwarded-host",
        "x-forwarded-proto",
        "x-forwarded-port",
        "true-client-ip",
        "cf-connecting-ip",
        "x-client-ip",
        "x-cluster-client-ip",
      ] {
        request.remove_header(name);
      }
      for name in &self.state.cfg.upstream.strip_headers {
        request.remove_header(name);
      }
    }
    if !trusted || !request.headers.contains_key("x-forwarded-host") {
      let host = crate::transport::context::request_host(
        &session.req_header().headers,
        &session.req_header().uri,
      );
      request.insert_header("x-forwarded-host", host)?;
    }
    if !trusted || !request.headers.contains_key("x-forwarded-proto") {
      let scheme = if session
        .digest()
        .is_some_and(|digest| digest.ssl_digest.is_some())
      {
        "https"
      } else {
        "http"
      };
      request.insert_header("x-forwarded-proto", scheme)?;
    }
    request.set_uri(
      ctx
        .upstream
        .as_ref()
        .expect("validated upstream URI")
        .clone(),
    );
    if !self.state.cfg.upstream.preserve_host || !request.headers.contains_key(HOST) {
      request.insert_header(HOST, self.state.proxy.host())?;
    }
    for name in &self.state.cfg.upstream.client_ip_headers {
      request.remove_header(name);
      if let Some(ip) = ctx.client_ip {
        request.insert_header(name.clone(), client_address_value(name, ip))?;
      }
    }
    remove_cookie(request, &self.state.cfg.pow.auth_cookie_name)?;
    Ok(())
  }
  async fn request_body_filter(
    &self,
    session: &mut Session,
    body: &mut Option<Bytes>,
    _: bool,
    ctx: &mut RequestContext,
  ) -> pingora::Result<()> {
    if session.as_ref().was_upgraded() {
      return Ok(());
    }
    if ctx.started.elapsed() >= self.state.cfg.server.request_timeout {
      ctx.failure = Some(StatusCode::REQUEST_TIMEOUT);
      *body = None;
      return Err(failure(StatusCode::REQUEST_TIMEOUT, "Request timed out"));
    }
    ctx.uploaded = ctx
      .uploaded
      .saturating_add(body.as_ref().map_or(0, Bytes::len));
    if ctx.uploaded > self.state.cfg.upstream.max_body_bytes {
      ctx.failure = Some(StatusCode::PAYLOAD_TOO_LARGE);
      *body = None;
      return Err(failure(
        StatusCode::PAYLOAD_TOO_LARGE,
        "Request body is too large",
      ));
    }
    Ok(())
  }
  async fn upstream_response_filter(
    &self,
    _: &mut Session,
    _: &mut pingora::http::ResponseHeader,
    _: &mut RequestContext,
  ) -> pingora::Result<()> {
    self.state.proxy.availability.record_success();
    Ok(())
  }
  async fn response_filter(
    &self,
    _: &mut Session,
    header: &mut pingora::http::ResponseHeader,
    ctx: &mut RequestContext,
  ) -> pingora::Result<()> {
    let upgraded = header.status == StatusCode::SWITCHING_PROTOCOLS;
    let nominated: Vec<http::HeaderName> = header
      .headers
      .get_all(http::header::CONNECTION)
      .iter()
      .filter_map(|value| value.to_str().ok())
      .flat_map(|value| value.split(','))
      .filter_map(|name| name.trim().parse().ok())
      .collect();
    for name in nominated {
      if !(upgraded && name == http::header::UPGRADE) {
        header.remove_header(&name);
      }
    }
    for name in [
      "connection",
      "keep-alive",
      "proxy-connection",
      "proxy-authenticate",
      "proxy-authorization",
      "te",
      "trailer",
      "upgrade",
    ] {
      if !(upgraded && matches!(name, "connection" | "upgrade")) {
        header.remove_header(name);
      }
    }
    if upgraded {
      header.insert_header(http::header::CONNECTION, "Upgrade")?;
    }
    header.insert_header("x-request-id", ctx.id.clone())?;
    Ok(())
  }
  async fn fail_to_proxy(
    &self,
    session: &mut Session,
    error: &Error,
    ctx: &mut RequestContext,
  ) -> FailToProxy {
    let status = ctx.failure.unwrap_or_else(|| match error.etype() {
      ErrorType::HTTPStatus(code) => StatusCode::from_u16(*code).unwrap_or(StatusCode::BAD_GATEWAY),
      ErrorType::ReadTimedout | ErrorType::WriteTimedout
        if error.esource() == &pingora::ErrorSource::Downstream =>
      {
        StatusCode::REQUEST_TIMEOUT
      }
      ErrorType::ConnectTimedout | ErrorType::ReadTimedout | ErrorType::WriteTimedout => {
        StatusCode::GATEWAY_TIMEOUT
      }
      _ if error.esource() == &pingora::ErrorSource::Downstream => StatusCode::BAD_REQUEST,
      _ => StatusCode::BAD_GATEWAY,
    });
    if ctx.failure.is_none()
      && !matches!(error.etype(), ErrorType::HTTPStatus(_))
      && matches!(
        status,
        StatusCode::BAD_GATEWAY | StatusCode::GATEWAY_TIMEOUT
      )
    {
      self
        .state
        .proxy
        .availability
        .record_failure(status.as_u16(), error);
    }
    if session.response_written().is_none() {
      let out = if matches!(session.req_header().method, Method::GET | Method::HEAD)
        && matches!(
          status,
          StatusCode::BAD_GATEWAY | StatusCode::GATEWAY_TIMEOUT
        ) {
        let (html, locale, policy) = render_page(
          &self.state,
          "pages/error.html.jinja",
          "",
          "fast",
          &session.req_header().headers,
          &session.req_header().uri,
        );
        page_response(
          status,
          html,
          locale,
          session.req_header().method == Method::HEAD,
          policy,
        )
      } else if status == StatusCode::REQUEST_TIMEOUT {
        response(status, "")
      } else {
        match status {
          StatusCode::PAYLOAD_TOO_LARGE => ApiError::PayloadTooLarge,
          StatusCode::GATEWAY_TIMEOUT => ApiError::GatewayTimeout,
          StatusCode::BAD_REQUEST => ApiError::InvalidRequest("Unable to read request body".into()),
          _ => ApiError::BadGateway,
        }
        .into_response()
      };
      session.set_keepalive(None);
      let _ = send(session, out, ctx).await;
    }
    FailToProxy {
      error_code: status.as_u16(),
      can_reuse_downstream: false,
    }
  }
  fn suppress_error_log(&self, _: &Session, _: &RequestContext, _: &Error) -> bool {
    true
  }
  async fn logging(&self, session: &mut Session, error: Option<&Error>, ctx: &mut RequestContext) {
    let status = session
      .response_written()
      .map_or(0, |header| header.status.as_u16());
    self.state.metrics.observe(
      status,
      ctx.started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64,
    );
    ctx.permit.take();
    if let Some(connection) = ctx.connection.take() {
      connection.finish_request(ctx.client_ip);
    }
    tracing::debug!(request_id = %ctx.id.to_str().unwrap_or_default(), client_ip = ?ctx.client_ip, method = %session.req_header().method, path = %session.req_header().uri.path(), status = session.response_written().map(|header| header.status.as_u16()), elapsed_us = ctx.started.elapsed().as_micros(), error = ?error, "HTTP request completed");
  }
}

#[cfg(test)]
mod tests {
  #[test]
  fn generated_request_ids_are_uuid_v7_and_unique_across_workers() {
    let workers: Vec<_> = (0..8)
      .map(|_| {
        std::thread::spawn(|| {
          (0..1024)
            .map(|_| {
              let value = super::new_request_id();
              let id = uuid::Uuid::parse_str(value.to_str().unwrap()).unwrap();
              assert_eq!(id.get_version(), Some(uuid::Version::SortRand));
              id
            })
            .collect::<Vec<_>>()
        })
      })
      .collect();
    let mut unique = std::collections::HashSet::new();
    for worker in workers {
      let ids = worker.join().unwrap();
      assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
      for id in ids {
        assert!(unique.insert(id));
      }
    }
  }
}
