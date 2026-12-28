use super::value::{IdleTimeout, Time};
use crate::defaults;
use rilgate_crypto::Secret;
use rilgate_protocol::{PowAlgorithm, PowVerification};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pow {
  pub default_algorithm: PowAlgorithm,
  pub challenge: Challenge,
  pub rate_limit: RateLimit,
  pub algorithms: Algorithms,
  pub stratum_pool: Option<StratumPool>,
}
impl Default for Pow {
  fn default() -> Self {
    Self {
      default_algorithm: PowAlgorithm::Fast,
      challenge: Challenge::default(),
      rate_limit: RateLimit::default(),
      algorithms: Algorithms::default(),
      stratum_pool: None,
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Challenge {
  pub ttl: Time,
  pub receipt_ttl: Time,
}
impl Default for Challenge {
  fn default() -> Self {
    Self {
      ttl: Time(defaults::DEFAULT_CHALLENGE_TTL),
      receipt_ttl: Time(defaults::DEFAULT_RECEIPT_TTL),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RateLimit {
  pub enabled: bool,
  pub max_clients: usize,
  pub client: ClientQuota,
  pub global: GlobalQuota,
}
impl Default for RateLimit {
  fn default() -> Self {
    Self {
      enabled: true,
      max_clients: defaults::DEFAULT_RATE_LIMIT_MAX_CLIENTS,
      client: ClientQuota::default(),
      global: GlobalQuota::default(),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClientQuota {
  pub burst: u32,
  pub refill_per_second: f64,
  pub ipv6_prefix: u8,
}
impl Default for ClientQuota {
  fn default() -> Self {
    Self {
      burst: defaults::DEFAULT_RATE_LIMIT_CLIENT_BURST,
      refill_per_second: defaults::DEFAULT_RATE_LIMIT_CLIENT_REFILL_PER_SECOND,
      ipv6_prefix: defaults::DEFAULT_RATE_LIMIT_CLIENT_IPV6_PREFIX,
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct GlobalQuota {
  pub burst: u32,
  pub refill_per_second: f64,
}
impl Default for GlobalQuota {
  fn default() -> Self {
    Self {
      burst: defaults::DEFAULT_RATE_LIMIT_GLOBAL_BURST,
      refill_per_second: defaults::DEFAULT_RATE_LIMIT_GLOBAL_REFILL_PER_SECOND,
    }
  }
}
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Algorithms {
  pub hashwx: HashWx,
  pub randomx: RandomX,
  pub refresh: Refresh,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Refresh {
  pub max: u64,
}
impl Default for Refresh {
  fn default() -> Self {
    Self {
      max: defaults::DEFAULT_REFRESH_MAX_SECONDS,
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RandomX {
  pub fallback: Option<Fallback>,
  pub challenge_ttl: Time,
  pub nonce_offset: usize,
  pub verifier_queue: usize,
  pub cache: Cache,
  pub verify: Verify,
  pub serve: Option<Serve>,
  pub difficulty: Difficulty,
  pub browser: Browser,
}
impl Default for RandomX {
  fn default() -> Self {
    Self {
      fallback: None,
      challenge_ttl: Time(defaults::DEFAULT_RANDOMX_CHALLENGE_TTL),
      nonce_offset: defaults::DEFAULT_RANDOMX_NONCE_OFFSET,
      verifier_queue: defaults::DEFAULT_RANDOMX_VERIFIER_QUEUE,
      cache: Cache::default(),
      verify: Verify::default(),
      serve: None,
      difficulty: Difficulty::default(),
      browser: Browser::default(),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cache {
  pub idle_timeout: IdleTimeout,
}
impl Default for Cache {
  fn default() -> Self {
    Self {
      idle_timeout: IdleTimeout(defaults::DEFAULT_RANDOMX_CACHE_IDLE_TIMEOUT),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Difficulty {
  pub base: u64,
  pub score_step: i32,
  pub max: u64,
}
impl Default for Difficulty {
  fn default() -> Self {
    Self {
      base: defaults::DEFAULT_RANDOMX_BASE_DIFFICULTY,
      score_step: defaults::DEFAULT_RANDOMX_SCORE_STEP,
      max: defaults::DEFAULT_RANDOMX_MAX_DIFFICULTY,
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Browser {
  pub module: String,
  pub max_workers: u8,
  pub store_cache: bool,
  pub job_details: bool,
}
impl Default for Browser {
  fn default() -> Self {
    Self {
      module: defaults::DEFAULT_RANDOMX_SOLVER_MODULE.into(),
      max_workers: defaults::DEFAULT_RANDOMX_BROWSER_WORKERS,
      store_cache: true,
      job_details: true,
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct StratumPool {
  pub pools: Vec<Pool>,
  pub proxies: Vec<rilgate_pool::Proxy>,
  pub failover: Failover,
  pub agent: String,
  pub timeout: PoolTimeout,
  pub keepalive_interval: Time,
  pub sessions: Sessions,
  pub job_sessions: JobSessions,
}
impl Default for StratumPool {
  fn default() -> Self {
    Self {
      proxies: Vec::new(),
      pools: vec![Pool {
        name: defaults::DEFAULT_POOL_NAME.into(),
        address: defaults::DEFAULT_POOL_ADDRESS.into(),
        login: Login::default(),
        tls: Default::default(),
        proxies: None,
      }],
      failover: Failover::default(),
      agent: defaults::DEFAULT_POOL_AGENT.into(),
      timeout: PoolTimeout::default(),
      keepalive_interval: Time(defaults::DEFAULT_POOL_KEEPALIVE_INTERVAL),
      sessions: Sessions::default(),
      job_sessions: JobSessions::default(),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pool {
  pub name: String,
  pub address: String,
  #[serde(default)]
  pub login: Login,
  #[serde(default)]
  pub tls: rilgate_pool::TlsConfig,
  #[serde(default)]
  pub proxies: Option<Vec<rilgate_pool::Proxy>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Login {
  pub user: Secret,
  pub password: Secret,
}
impl Default for Login {
  fn default() -> Self {
    Self {
      user: Secret(defaults::DEFAULT_POOL_LOGIN_USER.into()),
      password: Secret(defaults::DEFAULT_POOL_LOGIN_PASSWORD.into()),
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Failover {
  pub timeout: Time,
  pub cooldown: Time,
  pub job_attempts: usize,
  pub probe_interval: Option<Time>,
}
impl Default for Failover {
  fn default() -> Self {
    Self {
      timeout: Time(defaults::DEFAULT_POOL_FAILOVER_TIMEOUT),
      cooldown: Time(defaults::DEFAULT_POOL_FAILOVER_COOLDOWN),
      job_attempts: defaults::DEFAULT_POOL_JOB_ATTEMPTS,
      probe_interval: None,
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct PoolTimeout {
  pub connect: Time,
  pub submit: Time,
}
impl Default for PoolTimeout {
  fn default() -> Self {
    Self {
      connect: Time(defaults::DEFAULT_POOL_CONNECT_TIMEOUT),
      submit: Time(defaults::DEFAULT_POOL_SUBMIT_TIMEOUT),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sessions {
  pub max: usize,
  pub max_per_client: usize,
  pub share_idle_timeout: Time,
  pub max_rejected_shares: usize,
  pub ttl: Time,
}
impl Default for Sessions {
  fn default() -> Self {
    Self {
      max: defaults::DEFAULT_POOL_MAX_SESSIONS,
      max_per_client: defaults::DEFAULT_POOL_MAX_SESSIONS_PER_CLIENT,
      share_idle_timeout: Time(defaults::DEFAULT_POOL_SHARE_IDLE_TIMEOUT),
      max_rejected_shares: defaults::DEFAULT_POOL_MAX_REJECTED_SHARES,
      ttl: Time(defaults::DEFAULT_POOL_SESSION_TTL),
    }
  }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct JobSessions {
  pub mode: rilgate_pool::JobSessionMode,
  pub max: usize,
  pub idle: Time,
}
impl Default for JobSessions {
  fn default() -> Self {
    Self {
      mode: rilgate_pool::JobSessionMode::Pooled,
      max: defaults::DEFAULT_POOL_MAX_JOB_SESSIONS,
      idle: Time(defaults::DEFAULT_POOL_JOB_SESSION_IDLE_TIMEOUT),
    }
  }
}

pub use rilgate_pow_randomx::{DeadlinePolicy, HasherKind as Hasher};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Verify {
  pub mode: PowVerification,
  pub order: Vec<Hasher>,
  pub remote: Remote,
}
impl Default for Verify {
  fn default() -> Self {
    Self {
      mode: PowVerification::Gateway,
      order: vec![Hasher::Local],
      remote: Remote::default(),
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Remote {
  pub on_deadline_rejected: DeadlinePolicy,
  pub endpoint: Option<String>,
  pub server_name: Option<String>,
  pub timeout: Time,
  pub tls: RemoteTls,
}
impl Default for Remote {
  fn default() -> Self {
    Self {
      on_deadline_rejected: DeadlinePolicy::Fallback,
      endpoint: None,
      server_name: None,
      timeout: Time(defaults::DEFAULT_REMOTE_VERIFIER_TIMEOUT),
      tls: RemoteTls::default(),
    }
  }
}

impl Remote {
  /// The certificate name to verify: `server_name`, or else the endpoint host.
  pub fn effective_server_name(&self) -> Option<String> {
    self.server_name.clone().or_else(|| {
      let endpoint = url::Url::parse(self.endpoint.as_deref()?).ok()?;
      Some(endpoint.host_str()?.trim_matches(['[', ']']).to_owned())
    })
  }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RemoteTls {
  pub ca: Option<std::path::PathBuf>,
  pub client_cert: Option<std::path::PathBuf>,
  pub client_key: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Serve {
  pub listen: String,
  pub workers: usize,
  pub queue: usize,
  pub max_connections: usize,
  pub tls: ServeTls,
}
impl Default for Serve {
  fn default() -> Self {
    Self {
      listen: String::new(),
      workers: defaults::DEFAULT_VERIFIER_WORKERS,
      queue: defaults::DEFAULT_VERIFIER_QUEUE,
      max_connections: defaults::DEFAULT_VERIFIER_MAX_CONNECTIONS,
      tls: ServeTls::default(),
    }
  }
}
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServeTls {
  pub cert: Option<std::path::PathBuf>,
  pub key: Option<std::path::PathBuf>,
  pub client_ca: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct HashWx {
  pub nonces_per_seed: u32,
  pub difficulty: HashWxDifficulty,
}
impl Default for HashWx {
  fn default() -> Self {
    Self {
      nonces_per_seed: defaults::DEFAULT_HASHWX_NONCES_PER_SEED,
      difficulty: HashWxDifficulty::default(),
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct HashWxDifficulty {
  pub base: u64,
  pub score_step: i32,
  pub max: u64,
}
impl Default for HashWxDifficulty {
  fn default() -> Self {
    Self {
      base: defaults::DEFAULT_HASHWX_BASE_DIFFICULTY,
      score_step: defaults::DEFAULT_HASHWX_SCORE_STEP,
      max: defaults::DEFAULT_HASHWX_MAX_DIFFICULTY,
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fallback {
  pub algorithm: String,
  pub difficulty: u64,
  #[serde(default)]
  pub grant: super::challenge_hooks::FallbackGrant,
}
