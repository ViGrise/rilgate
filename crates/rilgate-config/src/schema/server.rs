use super::value::{Size, Time};
use crate::defaults;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
  pub listen: Listen,
  pub operations: Operations,
  pub watch_config: bool,
  pub upstream: Upstream,
  pub max_connections: usize,
  pub max_connections_per_client: usize,
  pub header_timeout: Time,
  pub idle_timeout: Time,
  pub max_requests: usize,
  pub h2_max_streams: u32,
  pub trusted_proxies: Vec<String>,
  #[serde(
    default,
    deserialize_with = "present",
    skip_serializing_if = "Option::is_none"
  )]
  pub client_ip_header: Option<String>,
  pub decision_log: crate::runtime::DecisionLog,
  pub request_timeout: Time,
  pub websocket_write_timeout: Time,
  pub shutdown_timeout: Time,
  pub backlog: u32,
}
impl Default for Server {
  fn default() -> Self {
    Self {
      listen: Listen::single(defaults::DEFAULT_LISTEN),
      operations: Operations::default(),
      watch_config: false,
      upstream: Upstream::default(),
      max_connections: defaults::DEFAULT_MAX_CONNECTIONS,
      max_connections_per_client: defaults::DEFAULT_MAX_CONNECTIONS_PER_CLIENT,
      header_timeout: Time(defaults::DEFAULT_HEADER_TIMEOUT),
      idle_timeout: Time(defaults::DEFAULT_IDLE_TIMEOUT),
      max_requests: defaults::DEFAULT_MAX_REQUESTS,
      h2_max_streams: defaults::DEFAULT_H2_MAX_STREAMS,
      trusted_proxies: vec![],
      client_ip_header: None,
      decision_log: Default::default(),
      request_timeout: Time(defaults::DEFAULT_REQUEST_TIMEOUT),
      websocket_write_timeout: Time(defaults::DEFAULT_WEBSOCKET_WRITE_TIMEOUT),
      shutdown_timeout: Time(defaults::DEFAULT_SHUTDOWN_TIMEOUT),
      backlog: defaults::DEFAULT_BACKLOG,
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Operations {
  pub reload: bool,
  pub listen: Listen,
  pub base_path: String,
  pub metrics: bool,
  pub readiness_timeout: Time,
}
impl Default for Operations {
  fn default() -> Self {
    Self {
      reload: false,
      listen: Listen::default(),
      base_path: defaults::DEFAULT_OPERATIONS_BASE_PATH.into(),
      metrics: false,
      readiness_timeout: Time(defaults::DEFAULT_READINESS_TIMEOUT),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Upstream {
  pub url: String,
  pub preserve_host: bool,
  pub max_body_size: Size,
  pub client_ip_headers: Vec<String>,
  pub strip_headers: Vec<String>,
  pub timeout: Timeout,
  pub dns_ttl: Time,
}
impl Default for Upstream {
  fn default() -> Self {
    Self {
      url: String::new(),
      preserve_host: true,
      max_body_size: Size(defaults::DEFAULT_UPSTREAM_MAX_BODY_BYTES),
      client_ip_headers: defaults::DEFAULT_UPSTREAM_CLIENT_IP_HEADERS
        .map(String::from)
        .into(),
      strip_headers: vec![],
      timeout: Timeout::default(),
      dns_ttl: Time(defaults::DEFAULT_UPSTREAM_DNS_TTL),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Timeout {
  pub connect: Time,
  pub read: Time,
  pub idle: Time,
}
impl Default for Timeout {
  fn default() -> Self {
    Self {
      connect: Time(defaults::DEFAULT_UPSTREAM_CONNECT_TIMEOUT),
      read: Time(defaults::DEFAULT_UPSTREAM_READ_TIMEOUT),
      idle: Time(defaults::DEFAULT_UPSTREAM_IDLE_TIMEOUT),
    }
  }
}

/// One listen address or a list of them. A single address serializes as a plain string.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listen(pub Vec<String>);
impl Listen {
  pub fn single(address: impl Into<String>) -> Self {
    Self(vec![address.into()])
  }
}
impl Serialize for Listen {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    match self.0.as_slice() {
      [only] => only.serialize(serializer),
      many => many.serialize(serializer),
    }
  }
}
impl<'de> Deserialize<'de> for Listen {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Form {
      One(String),
      Many(Vec<String>),
    }
    Ok(match Form::deserialize(deserializer)? {
      Form::One(address) => Self(vec![address]),
      Form::Many(addresses) => Self(addresses),
    })
  }
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
  deserializer: D,
) -> Result<Option<T>, D::Error> {
  T::deserialize(deserializer).map(Some)
}
