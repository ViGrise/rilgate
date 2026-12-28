pub(crate) async fn sample_host_load(interval: std::time::Duration) {
  let mut interval = tokio::time::interval(interval);
  let mut warned = false;
  loop {
    interval.tick().await;
    match rilgate_policy::read_host_load() {
      Some(averages) => rilgate_policy::HOST_LOAD.store(averages),
      None if !warned => {
        warned = true;
        tracing::warn!("host load average is unavailable, load conditions stay unknown");
      }
      None => {}
    }
  }
}
