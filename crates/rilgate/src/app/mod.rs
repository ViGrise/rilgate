mod bootstrap;
use rilgate_config::Config;
pub async fn build(config: Config) -> anyhow::Result<rilgate_gateway::transport::server::Gateway> {
  config.validate()?;
  let (challenge, pool) = bootstrap::services(&config)?;
  if config.pow.randomx_enabled {
    pool.spawn_probes(config.pow.difficulty.base);
  }
  rilgate_gateway::app::build(config, challenge, pool).await
}

pub fn validate(config: &Config) -> anyhow::Result<()> {
  config.validate()?;
  bootstrap::services(config)?;
  Ok(())
}
