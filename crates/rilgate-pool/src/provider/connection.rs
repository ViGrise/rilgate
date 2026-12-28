use crate::{StratumPoolConfig, StratumSession};
use anyhow::{Context, Result, anyhow};
use std::{
  collections::{BTreeMap, HashMap},
  fmt::Write,
  sync::Mutex,
  time::Duration,
};
use tokio::time::Instant;

#[derive(Default)]
struct PoolState {
  failed_at: Option<Instant>,
  connected: u64,
  failed: u64,
  failover: u64,
  probes_ok: u64,
  probes_failed: u64,
}

pub(super) struct Connections {
  config: StratumPoolConfig,
  transports: Vec<rilgate_stratum::transport::Transport>,
  states: Mutex<Vec<PoolState>>,
  proxies: Mutex<HashMap<(usize, usize), PoolState>>,
}

impl Connections {
  pub fn new(mut config: StratumPoolConfig) -> Result<Self> {
    for pool in &mut config.pools {
      pool.difficulty_mismatches = Default::default();
      pool.agent = config.agent.clone();
      pool.connect_timeout = config.connect_timeout;
      pool.submit_timeout = config.submit_timeout;
    }
    let transports = config
      .pools
      .iter()
      .map(rilgate_stratum::transport::Transport::new)
      .collect::<Result<Vec<_>>>()?;
    Ok(Self {
      transports,
      proxies: Mutex::new(HashMap::new()),
      states: Mutex::new(
        (0..config.pools.len())
          .map(|_| PoolState::default())
          .collect(),
      ),
      config,
    })
  }

  pub fn work_available(&self) -> bool {
    let states = self.states.lock().unwrap_or_else(|e| e.into_inner());
    states.is_empty()
      || states.iter().any(|state| {
        state
          .failed_at
          .is_none_or(|time| time.elapsed() >= self.config.cooldown)
      })
  }

  fn order(&self) -> Vec<usize> {
    let states = self.states.lock().unwrap_or_else(|e| e.into_inner());
    let eligible: Vec<_> = states
      .iter()
      .enumerate()
      .filter(|(_, state)| {
        state
          .failed_at
          .is_none_or(|time| time.elapsed() >= self.config.cooldown)
      })
      .map(|(index, _)| index)
      .collect();
    if eligible.is_empty() {
      (0..states.len()).collect()
    } else {
      eligible
    }
  }

  fn proxy_list(&self, index: usize) -> (usize, &[rilgate_stratum::config::Proxy]) {
    match &self.config.pools[index].proxies {
      Some(proxies) => (index + 1, proxies),
      None => (0, &self.config.proxies),
    }
  }

  async fn attempt(
    &self,
    index: usize,
    difficulty: u64,
    deadline: Instant,
  ) -> Result<Option<StratumSession>> {
    let pool = &self.config.pools[index];
    let (scope, proxies) = self.proxy_list(index);
    let mut order: Vec<Option<usize>> = {
      let states = self.proxies.lock().unwrap_or_else(|e| e.into_inner());
      (0..proxies.len())
        .filter(|i| {
          states.get(&(scope, *i)).is_none_or(|state| {
            state
              .failed_at
              .is_none_or(|time| time.elapsed() >= self.config.cooldown)
          })
        })
        .map(Some)
        .collect()
    };
    if order.is_empty() {
      order = if proxies.is_empty() {
        vec![None]
      } else {
        (0..proxies.len()).map(Some).collect()
      };
    }
    for proxy_index in order {
      if Instant::now() >= deadline {
        return Ok(None);
      }
      let proxy = proxy_index.map(|i| &proxies[i]);
      let result = tokio::time::timeout_at(
        deadline.min(Instant::now() + pool.connect_timeout),
        self.transports[index].connect(pool, proxy),
      )
      .await
      .context("Stratum pool connection timed out")
      .and_then(|result| result);
      // A path stopped by the request budget has not failed, so it starts no cooldown.
      if Instant::now() >= deadline {
        return Ok(None);
      }
      let connected = result.is_ok();
      if let Some(i) = proxy_index {
        let mut states = self.proxies.lock().unwrap_or_else(|e| e.into_inner());
        let state = states.entry((scope, i)).or_default();
        if connected {
          state.connected += 1;
          state.failed_at = None;
        } else {
          state.failed += 1;
          state.failed_at = Some(Instant::now());
        }
        drop(states);
      }
      match result {
        Ok(stream) => {
          return match tokio::time::timeout_at(
            deadline,
            StratumSession::login(pool, stream, difficulty),
          )
          .await
          {
            Ok(result) if Instant::now() < deadline => result.map(Some).inspect_err(|error| {
              tracing::warn!(pool = %pool.name, error = %error, "Stratum pool login failed");
            }),
            _ => Ok(None),
          };
        }
        Err(error) => {
          tracing::warn!(pool = %pool.name, proxy = proxy.map(|proxy| proxy.name.as_str()), error = %error, "Stratum connection attempt failed");
        }
      }
    }
    Err(anyhow!("Pool connection attempts failed"))
  }

  pub async fn connect(&self, difficulty: u64) -> Result<StratumSession> {
    let deadline = Instant::now() + self.config.failover_timeout;
    let order = self.order();
    for (position, &index) in order.iter().enumerate() {
      if Instant::now() >= deadline {
        break;
      }
      let pool = &self.config.pools[index];
      let result = self.attempt(index, difficulty, deadline).await;
      let mut connected_event = None;
      {
        let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
        let state = &mut states[index];
        match &result {
          Ok(Some(_)) => {
            if state.connected == 0 {
              connected_event = Some("Stratum pool connected");
            } else if state.failed_at.is_some() {
              connected_event = Some("Stratum pool connection recovered");
            }
            state.connected += 1;
            state.failed_at = None;
          }
          Ok(None) => {}
          Err(_) => {
            state.failed += 1;
            state.failed_at = Some(Instant::now());
            if position + 1 < order.len() {
              state.failover += 1;
            }
          }
        }
      }
      if let Some(message) = connected_event {
        tracing::info!(pool = %pool.name, "{message}");
      }
      match result {
        Ok(Some(session)) => return Ok(session),
        Ok(None) => break,
        Err(error) => {
          tracing::warn!(pool = %pool.name, error = %format!("{error:#}"), "Stratum pool connection or login failed");
        }
      }
    }
    Err(super::AllPoolsUnavailable.into())
  }

  /// Connects to and logs in to every pool once, as a request would, and records the outcome.
  /// A pool that fails enters cooldown, so requests use the fallback while it stays down; a pool
  /// that answers leaves cooldown, so requests use it again as soon as it recovers.
  pub async fn probe(&self, difficulty: u64) {
    for (index, pool) in self.config.pools.iter().enumerate() {
      let deadline = Instant::now() + self.config.failover_timeout;
      let result = self.attempt(index, difficulty, deadline).await;
      let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
      let state = &mut states[index];
      match result {
        Ok(Some(_session)) => {
          state.probes_ok += 1;
          if state.failed_at.take().is_some() {
            tracing::info!(pool = %pool.name, "Stratum pool probe succeeded; pool available again");
          }
        }
        Ok(None) => {}
        Err(error) => {
          state.probes_failed += 1;
          if state.failed_at.is_none() {
            tracing::warn!(pool = %pool.name, error = %format!("{error:#}"), "Stratum pool probe failed; pool in cooldown");
          }
          state.failed_at = Some(Instant::now());
        }
      }
    }
  }

  pub async fn readiness(&self, timeout: Duration) -> Vec<(String, bool)> {
    let mut results: Vec<_> = self
      .config
      .pools
      .iter()
      .map(|pool| (pool.name.clone(), false))
      .collect();
    let mut probes = tokio::task::JoinSet::new();
    for (index, pool) in self.config.pools.iter().enumerate() {
      let pool = pool.clone();
      let transport = self.transports[index].clone();
      let proxies = self.proxy_list(index).1.to_vec();
      probes.spawn(async move {
        let ready = tokio::time::timeout(timeout, async {
          let routes = proxies
            .iter()
            .map(Some)
            .chain(proxies.is_empty().then_some(None));
          for proxy in routes {
            if transport.connect(&pool, proxy).await.is_ok() {
              return true;
            }
          }
          false
        })
        .await
        .unwrap_or(false);
        (index, ready)
      });
    }
    while let Some(result) = probes.join_next().await {
      if let Ok((index, ready)) = result {
        results[index].1 = ready;
      }
    }
    results
  }

  pub fn metrics(&self) -> String {
    let states = self.states.lock().unwrap_or_else(|e| e.into_inner());
    let mut text = String::from("# TYPE rilgate_stratum_pool_connections_total counter\n");
    for (pool, state) in self.config.pools.iter().zip(states.iter()) {
      for (outcome, value) in [("connected", state.connected), ("failed", state.failed)] {
        let _ = writeln!(
          text,
          "rilgate_stratum_pool_connections_total{{pool=\"{}\",outcome=\"{outcome}\"}} {value}",
          pool.name
        );
      }
    }
    text.push_str("# TYPE rilgate_stratum_pool_probes_total counter\n");
    for (pool, state) in self.config.pools.iter().zip(states.iter()) {
      for (outcome, value) in [("ok", state.probes_ok), ("failed", state.probes_failed)] {
        let _ = writeln!(
          text,
          "rilgate_stratum_pool_probes_total{{pool=\"{}\",outcome=\"{outcome}\"}} {value}",
          pool.name
        );
      }
    }
    text.push_str("# TYPE rilgate_stratum_pool_failover_total counter\n");
    for (pool, state) in self.config.pools.iter().zip(states.iter()) {
      let _ = writeln!(
        text,
        "rilgate_stratum_pool_failover_total{{from=\"{}\"}} {}",
        pool.name, state.failover
      );
    }
    drop(states);
    text.push_str("# TYPE rilgate_stratum_pool_difficulty_mismatch_total counter\n");
    for pool in &self.config.pools {
      let _ = writeln!(
        text,
        "rilgate_stratum_pool_difficulty_mismatch_total{{pool=\"{}\"}} {}",
        pool.name,
        pool
          .difficulty_mismatches
          .load(std::sync::atomic::Ordering::Relaxed)
      );
    }
    text.push_str("# TYPE rilgate_stratum_proxy_connections_total counter\n");
    let states = self.proxies.lock().unwrap_or_else(|e| e.into_inner());
    let mut counters: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    let lists = std::iter::once((0, self.config.proxies.as_slice())).chain(
      self
        .config
        .pools
        .iter()
        .enumerate()
        .filter_map(|(i, pool)| pool.proxies.as_deref().map(|proxies| (i + 1, proxies))),
    );
    for (scope, proxies) in lists {
      for (index, proxy) in proxies.iter().enumerate() {
        let counter = counters.entry(&proxy.name).or_default();
        if let Some(state) = states.get(&(scope, index)) {
          counter.0 += state.connected;
          counter.1 += state.failed;
        }
      }
    }
    for (proxy, (connected, failed)) in counters {
      for (outcome, value) in [("connected", connected), ("failed", failed)] {
        let _ = writeln!(
          text,
          "rilgate_stratum_proxy_connections_total{{proxy=\"{proxy}\",outcome=\"{outcome}\"}} {value}"
        );
      }
    }
    text
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use rilgate_crypto::Secret;
  use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
  };

  fn config(port: u16) -> StratumPoolConfig {
    StratumPoolConfig {
      pools: (0..4)
        .map(|index| rilgate_stratum::StratumConfig {
          name: format!("pool{index}"),
          host: "127.0.0.1".into(),
          port,
          user: Secret("x+{difficulty}".into()),
          password: Secret("x".into()),
          agent: "test".into(),
          connect_timeout: Duration::from_secs(1),
          submit_timeout: Duration::from_secs(1),
          keepalive_interval: Duration::from_secs(60),
          tls: Default::default(),
          proxies: None,
          difficulty_mismatches: Default::default(),
        })
        .collect(),
      proxies: vec![],
      cooldown: Duration::from_secs(30),
      job_attempts: 2,
      probe_interval: None,
      agent: "test".into(),
      connect_timeout: Duration::from_secs(1),
      submit_timeout: Duration::from_secs(1),
      failover_timeout: Duration::from_millis(1500),
      max_sessions: 4,
      max_sessions_per_client: 2,
      share_idle_timeout: std::time::Duration::from_secs(60),
      max_rejected_shares: 4,
      session_ttl: Duration::from_secs(60),
      job_session_mode: crate::JobSessionMode::Pooled,
      max_job_sessions: 1,
      job_session_idle: Duration::from_secs(30),
    }
  }

  async fn hanging_listener() -> (u16, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
      let mut streams = Vec::new();
      loop {
        streams.push(listener.accept().await.unwrap().0);
      }
    });
    (port, task)
  }

  #[tokio::test(start_paused = true)]
  async fn work_availability_tracks_failures_cooldown_and_reconnection() {
    let connections = Connections::new(config(1)).unwrap();
    assert!(connections.work_available());
    for state in connections.states.lock().unwrap().iter_mut() {
      state.failed_at = Some(Instant::now());
    }
    assert!(!connections.work_available());
    tokio::time::advance(Duration::from_secs(30)).await;
    assert!(connections.work_available());
    for state in connections.states.lock().unwrap().iter_mut() {
      state.failed_at = Some(Instant::now());
    }
    connections.states.lock().unwrap()[0].failed_at = None;
    assert!(connections.work_available());
    let mut empty = config(1);
    empty.pools.clear();
    assert!(Connections::new(empty).unwrap().work_available());
  }

  #[tokio::test]
  async fn hanging_pools_stop_at_budget_and_only_real_failures_enter_cooldown() {
    let (port, server) = hanging_listener().await;
    let connections = Connections::new(config(port)).unwrap();
    let start = Instant::now();
    let error = connections.connect(1000).await.err().unwrap();
    assert_eq!(error.to_string(), "All Stratum pools are unavailable");
    let elapsed = start.elapsed();
    assert!(
      (Duration::from_millis(1400)..Duration::from_millis(2200)).contains(&elapsed),
      "elapsed: {elapsed:?}"
    );
    let states = connections.states.lock().unwrap();
    assert!(states[0].failed_at.is_some());
    assert!(
      states[1..]
        .iter()
        .all(|state| state.failed_at.is_none() && state.failed == 0)
    );
    drop(states);
    server.abort();
  }

  #[tokio::test]
  async fn budget_cut_proxy_does_not_enter_cooldown_or_try_more_routes() {
    let (port, server) = hanging_listener().await;
    let mut config = config(port);
    config.proxies = (0..4)
      .map(|index| rilgate_stratum::config::Proxy {
        name: format!("proxy{index}"),
        url: Secret(format!("http://127.0.0.1:{port}")),
        username: None,
        password: None,
      })
      .collect();
    let connections = Connections::new(config).unwrap();
    assert!(connections.connect(1000).await.is_err());
    let proxies = connections.proxies.lock().unwrap();
    assert!(proxies[&(0, 0)].failed_at.is_some());
    assert!(!proxies.contains_key(&(0, 1)));
    assert_eq!(proxies.len(), 1);
    assert!(
      connections
        .states
        .lock()
        .unwrap()
        .iter()
        .all(|state| state.failed_at.is_none())
    );
    server.abort();
  }

  #[tokio::test]
  async fn backup_pool_connects_within_remaining_budget() {
    let (port, hanging) = hanging_listener().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = config(port);
    config.pools[1].port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
      let (mut stream, _) = listener.accept().await.unwrap();
      let mut byte = [0];
      while {
        stream.read_exact(&mut byte).await.unwrap();
        byte[0] != b'\n'
      } {}
      let response = format!(
        "{{\"id\":1,\"result\":{{\"id\":\"backup\",\"job\":{{\"blob\":\"{}\",\"job_id\":\"job\",\"seed_hash\":\"{}\",\"target\":\"ffffffff\",\"algo\":\"rx/0\"}}}}}}\n",
        "00".repeat(64),
        "ab".repeat(32)
      );
      stream.write_all(response.as_bytes()).await.unwrap();
    });
    let connections = Connections::new(config).unwrap();
    assert_eq!(connections.connect(1000).await.unwrap().rpc_id, "backup");
    assert!(connections.states.lock().unwrap()[0].failed_at.is_some());
    server.await.unwrap();
    hanging.abort();
  }

  #[tokio::test]
  async fn probes_mark_a_down_pool_and_release_it_once_it_answers() {
    let reserved = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = reserved.local_addr().unwrap();
    drop(reserved);
    let mut config = config(address.port());
    config.pools.truncate(1);
    let connections = Connections::new(config).unwrap();
    connections.probe(1000).await;
    assert!(
      !connections.work_available(),
      "a refused probe puts the only pool in cooldown without a request"
    );
    let listener = TcpListener::bind(address).await.unwrap();
    let server = tokio::spawn(async move {
      let (mut stream, _) = listener.accept().await.unwrap();
      let mut byte = [0];
      while {
        stream.read_exact(&mut byte).await.unwrap();
        byte[0] != b'\n'
      } {}
      let response = format!(
        "{{\"id\":1,\"result\":{{\"id\":\"probe\",\"job\":{{\"blob\":\"{}\",\"job_id\":\"job\",\"seed_hash\":\"{}\",\"target\":\"ffffffff\",\"algo\":\"rx/0\"}}}}}}\n",
        "00".repeat(64),
        "ab".repeat(32)
      );
      stream.write_all(response.as_bytes()).await.unwrap();
    });
    connections.probe(1000).await;
    assert!(
      connections.work_available(),
      "a pool that logs in again leaves cooldown before it expires"
    );
    server.await.unwrap();
    assert!(
      connections
        .metrics()
        .contains("rilgate_stratum_pool_probes_total{pool=\"pool0\",outcome=\"failed\"} 1")
    );
  }
}
