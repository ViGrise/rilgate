use std::{net::SocketAddr, sync::Arc};

use rilgate_config::schema::policy::{
  Action, Condition, Definition, PolicyDocument, Rule, StringMatch,
};
use rilgate_config::{
  BrowserConfig, ChallengePolicy, Config, Configuration, DifficultyConfig, Environment,
  PowAlgorithm, PowConfig, Secret, StratumPoolConfig, UpstreamConfig, VerificationModes, WebConfig,
};

pub fn config() -> Config {
  Arc::new(Configuration {
    challenge_hooks: Arc::new(Default::default()),
    env: Environment::Development,
    operations_listen_addresses: vec![],
    secret_generated: false,
    listen_addresses: vec![SocketAddr::from(([127, 0, 0, 1], 0))],
    app_port: 0,
    server: Default::default(),
    upstream: UpstreamConfig {
      url: "http://127.0.0.1:3000".into(),
      preserve_host: false,
      max_body_bytes: 1024,
      client_ip_headers: ["x-forwarded-for", "x-real-ip", "forwarded"]
        .map(http::HeaderName::from_static)
        .into(),
      strip_headers: vec![],
      connect_timeout: std::time::Duration::from_secs(1),
      read_timeout: std::time::Duration::from_secs(2),
      idle_timeout: std::time::Duration::from_secs(90),
      dns_ttl: std::time::Duration::from_secs(60),
    },
    open_graph: Default::default(),
    web: WebConfig {
      name: "Rilgate".into(),
      website_url: "https://rilgate.com".into(),
      base_path: "/.well-known/test-pow".into(),
      // A distinct denial status lets tests tell a denial from an upstream 200 response.
      responses: rilgate_web::config::ResponseConfig {
        deny_status: http::StatusCode::FORBIDDEN,
        ..Default::default()
      },
      ..Default::default()
    },
    pow: PowConfig {
      hooks: Default::default(),
      randomx_fallback: None,
      hashwx_enabled: false,
      refresh_max_seconds: 10,
      hashwx: rilgate_config::HashWxConfig {
        nonces_per_seed: 65536,
        difficulty: DifficultyConfig {
          base: 50000,
          weight_step: 10,
          max: 5000000,
        },
        ttl: 60,
      },
      verification: VerificationModes::default(),
      randomx_enabled: true,
      default_algorithm: PowAlgorithm::Fast,
      signing_key: Secret("test-shared-signing-key-with-32-bytes".into()),
      auth_signing_key: Secret("test-auth-signing-key-with-32-bytes".into()),
      signing_keys: Default::default(),
      auth_signing_keys: Default::default(),
      challenge_ttl_seconds: 60,
      randomx_challenge_ttl_seconds: 3600,
      receipt_ttl_seconds: 30,
      auth_ttl_seconds: 300,
      auth_binding: Default::default(),
      auth_domains: Default::default(),
      auth_cookie_name: "rilgate_auth".into(),
      nonce_offset: 39,
      verifier_queue_capacity: 8,
      randomx_verify: Default::default(),
      randomx_cache_idle_timeout: std::time::Duration::from_secs(1800),
      rate_limit: Default::default(),
      stratum_pool: StratumPoolConfig {
        proxies: Vec::new(),
        pools: vec![rilgate_pool::StratumConfig {
          name: "default".into(),
          difficulty_mismatches: Default::default(),
          tls: Default::default(),
          proxies: None,
          host: "127.0.0.1".into(),
          port: 3333,
          user: Secret("x+{difficulty}".into()),
          password: Secret("x".into()),
          agent: "test".into(),
          connect_timeout: std::time::Duration::from_secs(1),
          submit_timeout: std::time::Duration::from_secs(1),
          keepalive_interval: std::time::Duration::from_secs(60),
        }],
        failover_timeout: std::time::Duration::from_secs(15),
        cooldown: std::time::Duration::from_secs(30),
        job_attempts: 2,
        probe_interval: None,
        agent: "test".into(),
        connect_timeout: std::time::Duration::from_secs(1),
        submit_timeout: std::time::Duration::from_secs(1),
        max_sessions: 4,
        max_sessions_per_client: 2,
        share_idle_timeout: std::time::Duration::from_secs(60),
        max_rejected_shares: 4,
        session_ttl: std::time::Duration::from_secs(10),
        max_job_sessions: 2,
        job_session_mode: rilgate_pool::JobSessionMode::Pooled,
        job_session_idle: std::time::Duration::from_secs(5),
      },
      difficulty: DifficultyConfig {
        base: 1000,
        weight_step: 10,
        max: 32_000,
      },
      policy: PolicyDocument {
        policy: Definition {
          default_action: Some(Action::Allow),
          rules: Some(vec![Rule {
            name: "protected".into(),
            when: Condition {
              path: Some(StringMatch {
                prefix: Some("/protected".into()),
                ..Default::default()
              }),
              ..Default::default()
            },
            action: Action::Challenge,
            score: None,
            challenge: Some(ChallengePolicy {
              hook: None,
              steps: None,
              algorithm: Some(PowAlgorithm::Fast),
              difficulty: Some(1),
            }),
          }]),
          score: None,
        },
        ..Default::default()
      },
      browser: BrowserConfig {
        solver_module_path: "/static/js/solvers/randomx/solver.js".into(),
        max_workers: 8,
        store_cache: true,
        job_details: true,
      },
    },
  })
}
