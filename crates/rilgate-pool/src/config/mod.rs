#[derive(Debug, Clone, Copy, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobSessionMode {
  Pooled,
  PerChallenge,
}

#[derive(Debug, Clone)]
pub struct StratumPoolConfig {
  pub proxies: Vec<rilgate_stratum::config::Proxy>,
  pub pools: Vec<rilgate_stratum::StratumConfig>,
  pub failover_timeout: std::time::Duration,
  pub cooldown: std::time::Duration,
  /// How many sessions a challenge tries for a job before it fails.
  pub job_attempts: usize,
  /// How often every pool is tried in the background; `None` tries pools only for requests.
  pub probe_interval: Option<std::time::Duration>,
  pub agent: String,
  pub connect_timeout: std::time::Duration,
  pub submit_timeout: std::time::Duration,
  pub max_sessions: usize,
  pub max_sessions_per_client: usize,
  pub share_idle_timeout: std::time::Duration,
  pub max_rejected_shares: usize,
  pub session_ttl: std::time::Duration,
  pub job_session_mode: JobSessionMode,
  pub max_job_sessions: usize,
  /// How long a pooled session may sit unused before it is closed.
  pub job_session_idle: std::time::Duration,
}

impl StratumPoolConfig {
  pub fn validate(&self) -> anyhow::Result<()> {
    anyhow::ensure!(
      (1..=4096).contains(&self.max_sessions_per_client),
      "pow.stratum_pool.sessions.max_per_client must be between 1 and 4096"
    );
    anyhow::ensure!(
      (1..=100).contains(&self.max_rejected_shares),
      "pow.stratum_pool.sessions.max_rejected_shares must be between 1 and 100"
    );
    anyhow::ensure!(
      (1..=4096).contains(&self.max_sessions),
      "pow.stratum_pool.sessions.max must be between 1 and 4096"
    );
    anyhow::ensure!(
      (1..=4096).contains(&self.max_job_sessions)
        && (self.job_session_mode == JobSessionMode::PerChallenge
          || self.max_job_sessions <= self.max_sessions),
      "pow.stratum_pool.job_sessions.max must not exceed pow.stratum_pool.sessions.max, because \
       pooled job sessions hold permits from the same budget as WebSocket sessions"
    );
    for (path, duration) in [
      ("timeout.connect", self.connect_timeout),
      ("timeout.submit", self.submit_timeout),
      ("sessions.ttl", self.session_ttl),
      ("sessions.share_idle_timeout", self.share_idle_timeout),
      ("job_sessions.idle", self.job_session_idle),
    ] {
      anyhow::ensure!(
        !duration.is_zero() && duration <= std::time::Duration::from_secs(31_536_000),
        "pow.stratum_pool.{path}: expected a positive duration of at most one year"
      );
    }
    anyhow::ensure!(
      (1..=10).contains(&self.job_attempts),
      "pow.stratum_pool.failover.job_attempts: expected 1 to 10"
    );
    for pool in &self.pools {
      anyhow::ensure!(
        (std::time::Duration::from_secs(5)..=std::time::Duration::from_secs(600))
          .contains(&pool.keepalive_interval),
        "pow.stratum_pool.keepalive_interval: expected 5s to 10m"
      );
    }
    anyhow::ensure!(
      (1..=8).contains(&self.pools.len()),
      "pow.stratum_pool.pools: expected 1 to 8 pools"
    );
    anyhow::ensure!(
      (std::time::Duration::from_secs(1)..=std::time::Duration::from_secs(600))
        .contains(&self.cooldown),
      "pow.stratum_pool.failover.cooldown: expected 1s to 10m"
    );
    anyhow::ensure!(
      self.probe_interval.is_none_or(|interval| {
        (std::time::Duration::from_secs(1)..=std::time::Duration::from_secs(600))
          .contains(&interval)
      }),
      "pow.stratum_pool.failover.probe_interval: expected 1s to 10m"
    );
    anyhow::ensure!(
      (std::time::Duration::from_secs(1)..=std::time::Duration::from_secs(300))
        .contains(&self.failover_timeout),
      "pow.stratum_pool.failover.timeout: expected 1s to 5m"
    );
    anyhow::ensure!(
      self.failover_timeout >= self.connect_timeout,
      "pow.stratum_pool.failover.timeout must be at least pow.stratum_pool.timeout.connect"
    );
    Ok(())
  }
}
