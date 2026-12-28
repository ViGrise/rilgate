use ipnet::IpNet;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionLog {
  #[default]
  Off,
  Deny,
  Challenge,
  All,
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
  pub operations_reload: bool,
  pub operations_base_path: String,
  pub operations_metrics: bool,
  pub operations_readiness_timeout: std::time::Duration,
  pub watch_config: bool,
  pub max_connections: usize,
  pub max_connections_per_client: usize,
  pub header_timeout: std::time::Duration,
  pub idle_timeout: std::time::Duration,
  pub max_requests: usize,
  pub h2_max_streams: u32,
  pub trusted_proxies: Vec<IpNet>,
  pub client_ip_header: Option<http::HeaderName>,
  pub decision_log: DecisionLog,
  pub request_timeout: std::time::Duration,
  pub websocket_write_timeout: std::time::Duration,
  /// How long open connections may finish after the listeners close.
  pub shutdown_timeout: std::time::Duration,
  pub backlog: u32,
}

impl Default for ServerConfig {
  fn default() -> Self {
    let defaults = crate::schema::server::Server::default();
    Self {
      operations_reload: defaults.operations.reload,
      operations_base_path: defaults.operations.base_path,
      operations_metrics: defaults.operations.metrics,
      operations_readiness_timeout: defaults.operations.readiness_timeout.0,
      watch_config: defaults.watch_config,
      max_connections: defaults.max_connections,
      max_connections_per_client: defaults.max_connections_per_client,
      header_timeout: defaults.header_timeout.0,
      idle_timeout: defaults.idle_timeout.0,
      max_requests: defaults.max_requests,
      h2_max_streams: defaults.h2_max_streams,
      trusted_proxies: vec![],
      client_ip_header: None,
      decision_log: defaults.decision_log,
      request_timeout: defaults.request_timeout.0,
      websocket_write_timeout: defaults.websocket_write_timeout.0,
      shutdown_timeout: defaults.shutdown_timeout.0,
      backlog: defaults.backlog,
    }
  }
}

impl ServerConfig {
  pub fn validate(&self) -> anyhow::Result<()> {
    anyhow::ensure!(
      (1..=1_000_000).contains(&self.max_connections),
      "server.max_connections must be between 1 and 1000000"
    );
    anyhow::ensure!(
      (1..=1_000_000).contains(&self.max_connections_per_client),
      "server.max_connections_per_client must be between 1 and 1000000"
    );
    for (name, value) in [
      ("header_timeout", self.header_timeout),
      ("idle_timeout", self.idle_timeout),
    ] {
      anyhow::ensure!(
        (std::time::Duration::from_millis(1)..=std::time::Duration::from_secs(600))
          .contains(&value),
        "server.{name} must be between 1ms and 10m"
      );
    }
    anyhow::ensure!(
      (1..=1_000_000).contains(&self.max_requests),
      "server.max_requests must be between 1 and 1000000"
    );
    anyhow::ensure!(
      (1..=1024).contains(&self.h2_max_streams),
      "server.h2_max_streams must be between 1 and 1024"
    );
    let base_path = &self.operations_base_path;
    anyhow::ensure!(
      (base_path.is_empty() || base_path.starts_with('/'))
        && !base_path.ends_with('/')
        && !base_path
          .split('/')
          .any(|segment| segment == "." || segment == "..")
        && !base_path.chars().any(|c| c.is_control()
          || matches!(
            c,
            '"' | '\'' | '<' | '>' | '\\' | '?' | '#' | '{' | '}' | '%' | ' '
          )),
      "server.operations.base_path must be empty or a safe URL path that starts with / and has no trailing slash"
    );
    anyhow::ensure!(
      (!self.operations_readiness_timeout.is_zero()
        && self.operations_readiness_timeout <= std::time::Duration::from_secs(30)),
      "server.operations.readiness_timeout must be positive and at most 30s"
    );
    anyhow::ensure!(
      (std::time::Duration::from_secs(1)..=std::time::Duration::from_secs(600))
        .contains(&self.request_timeout),
      "server.request_timeout must be between 1s and 10m"
    );
    anyhow::ensure!(
      (std::time::Duration::from_millis(100)..=std::time::Duration::from_secs(60))
        .contains(&self.websocket_write_timeout),
      "server.websocket_write_timeout must be between 100ms and 1m"
    );
    anyhow::ensure!(
      (std::time::Duration::from_secs(1)..=std::time::Duration::from_secs(600))
        .contains(&self.shutdown_timeout),
      "server.shutdown_timeout must be between 1s and 10m"
    );
    anyhow::ensure!(
      (1..=65_535).contains(&self.backlog),
      "server.backlog must be between 1 and 65535"
    );
    anyhow::ensure!(
      self.trusted_proxies.len() <= 64,
      "At most 64 trusted proxy networks are supported"
    );
    Ok(())
  }
}
