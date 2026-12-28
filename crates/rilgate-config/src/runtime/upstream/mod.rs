#[derive(Debug, Clone)]
pub struct UpstreamConfig {
  pub url: String,
  pub preserve_host: bool,
  pub max_body_bytes: usize,
  pub client_ip_headers: Vec<http::HeaderName>,
  pub strip_headers: Vec<http::HeaderName>,
  pub connect_timeout: std::time::Duration,
  pub read_timeout: std::time::Duration,
  /// How long an unused connection stays open for the next request.
  pub idle_timeout: std::time::Duration,
  /// How long the addresses of the upstream host are used before the next lookup.
  pub dns_ttl: std::time::Duration,
}

impl UpstreamConfig {
  pub fn validate(&self) -> anyhow::Result<()> {
    use anyhow::ensure;
    ensure!(
      self.strip_headers.len() <= 64,
      "server.upstream.strip_headers: at most 64 headers are supported"
    );
    let url = url::Url::parse(&self.url)?;
    ensure!(
      matches!(url.scheme(), "http" | "https") && url.host_str().is_some(),
      "server.upstream.url must be an HTTP or HTTPS URL with a host"
    );
    ensure!(
      url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none(),
      "server.upstream.url cannot contain credentials, a query, or a fragment"
    );
    ensure!(
      (!self.connect_timeout.is_zero()
        && self.connect_timeout <= std::time::Duration::from_secs(31_536_000))
        && (!self.read_timeout.is_zero()
          && self.read_timeout <= std::time::Duration::from_secs(31_536_000)),
      "server.upstream.timeout: timeouts must be positive and at most one year"
    );
    let bounds = std::time::Duration::from_secs(1)..=std::time::Duration::from_secs(3600);
    ensure!(
      bounds.contains(&self.idle_timeout),
      "server.upstream.timeout.idle: expected 1s to 1h"
    );
    ensure!(
      bounds.contains(&self.dns_ttl),
      "server.upstream.dns_ttl: expected 1s to 1h"
    );
    Ok(())
  }
}
