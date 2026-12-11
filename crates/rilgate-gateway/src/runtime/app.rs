use super::{policy::PolicyServices, state::AppState};
use crate::{
  proxy::client::ProxyService,
  transport::{rate_limit::RateLimiter, server::Gateway},
};
use anyhow::Result;
use rilgate_config::Config;
use std::sync::Arc;

pub async fn build(
  cfg: Config,
  pow: Arc<rilgate_challenge::ChallengeService>,
  pool: Arc<rilgate_pool::StratumPoolProvider>,
) -> Result<Gateway> {
  cfg.validate()?;
  let proxy = Arc::new(ProxyService::new(cfg.upstream.clone())?);
  let web_config = cfg.web.clone();
  let web = tokio::task::spawn_blocking(move || rilgate_web::WebManager::new(web_config)).await??;
  let web_runtime = Arc::new(rilgate_web::runtime::watcher::runtime(&web));
  let limiter = Arc::new(RateLimiter::new(cfg.pow.rate_limit.clone())?);
  let policy_services = Arc::new(arc_swap::ArcSwap::from_pointee(PolicyServices::new(
    &cfg.pow.policy,
    &pow.lookup_plan(),
  )?));
  let hooks = Arc::new(rilgate_challenge_hooks::ChallengeHooks::new(
    cfg.challenge_hooks.clone(),
  )?);
  let until_expiry = cfg
    .pow
    .hooks
    .iter()
    .filter(|(_, h)| h.fallback_grant == rilgate_challenge::FallbackGrant::UntilExpiry)
    .map(|(name, _)| name.clone())
    .chain(
      cfg
        .pow
        .randomx_fallback
        .as_ref()
        .filter(|f| f.grant == rilgate_challenge::FallbackGrant::UntilExpiry)
        .map(|_| rilgate_protocol::RANDOMX_FALLBACK.to_string()),
    )
    .collect();
  Ok(Gateway::new(AppState {
    trap_signer: rilgate_crypto::token::TokenSigner::rotating(
      cfg.pow.signing_key.expose().as_bytes(),
      rilgate_crypto::token::TokenPurpose::Honeypot,
      &cfg.pow.signing_keys,
    )?,
    websocket_sessions: Arc::new(Default::default()),
    hooks,
    until_expiry,
    challenge_header: format!("{}-challenge", cfg.web.brand_id).parse()?,
    challenge_url_header: format!("{}-challenge-url", cfg.web.brand_id).parse()?,
    randomx_fallback_active: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    connections: Arc::new(tokio::sync::Semaphore::new(cfg.server.max_connections)),
    requests: Arc::new(tokio::sync::Semaphore::new(cfg.server.max_requests)),
    probes: Arc::new(tokio::sync::Semaphore::new(1)),
    metrics: Arc::new(Default::default()),
    open_graph: Arc::new(crate::open_graph::OpenGraphService::new(
      cfg.open_graph.clone(),
      &pow.sets(),
      &pow.geoip(),
    )?),
    cfg,
    policy_services,
    pow,
    pool,
    proxy,
    web,
    web_runtime,
    limiter,
    shutdown: tokio_util::sync::CancellationToken::new(),
  }))
}
