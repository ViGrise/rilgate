use super::messages::{self, ClientWsMessage, ServerWsMessage};
use crate::runtime::state::AppState;
use anyhow::{Result, anyhow};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};
type WebSocket = WebSocketStream<tokio::io::DuplexStream>;
use futures_util::{SinkExt, StreamExt};
use rilgate_pool::StratumEvent;
use rilgate_pow::target::{PoolTarget, hash_meets_difficulty, hash_meets_pool_target};
use rilgate_protocol::{PowAlgorithm, PowVerification};
use std::{collections::VecDeque, time::Duration};
use tokio::time::{Instant, sleep_until};

const SUBMITTED_SHARES: usize = 16;

pub async fn handle(socket: WebSocket, state: AppState, difficulty: u64, host: String) {
  if let Err(error) = run(socket, state, difficulty, host).await {
    tracing::warn!(?error, "PoW WebSocket session ended with an error");
  }
}

async fn run(socket: WebSocket, state: AppState, difficulty: u64, host: String) -> Result<()> {
  let write_timeout = state.cfg.server.websocket_write_timeout;
  if state.pow.verification(PowAlgorithm::RandomX) != PowVerification::PoolShare {
    return Err(anyhow!("WebSocket verification is disabled"));
  }

  let (mut ws_tx, mut ws_rx) = socket.split();
  let mut stratum = match state.pool.connect(difficulty).await {
    Ok(session) => session,
    Err(error) => {
      send_ws(
        &mut ws_tx,
        write_timeout,
        ServerWsMessage::Error {
          message: "Stratum pool connection unavailable".into(),
          code: error
            .is::<rilgate_pool::provider::AllPoolsUnavailable>()
            .then(|| "work_unavailable".into()),
        },
      )
      .await?;
      return Err(error);
    }
  };
  let session_deadline = Instant::now() + state.cfg.pow.stratum_pool.session_ttl;

  send_ws(
    &mut ws_tx,
    write_timeout,
    messages::job(
      stratum.current_job.clone(),
      difficulty,
      state.cfg.pow.nonce_offset,
    ),
  )
  .await?;

  let mut submitted: VecDeque<(String, String)> = VecDeque::new();
  let mut pending_submit: Option<(u64, Instant)> = None;

  let keepalive = stratum.keepalive_interval();
  let mut next_keepalive = keepalive.map(|interval| Instant::now() + interval);
  let mut share_deadline = Instant::now() + state.cfg.pow.stratum_pool.share_idle_timeout;
  let mut rejected = 0;
  loop {
    if rejected >= state.cfg.pow.stratum_pool.max_rejected_shares {
      tokio::time::timeout(write_timeout, ws_tx.send(Message::Close(None))).await??;
      return Ok(());
    }
    tokio::select! {
      _ = sleep_until(share_deadline) => {
        tokio::time::timeout(write_timeout, ws_tx.send(Message::Close(None))).await??;
        return Ok(());
      }
      _ = sleep_until(session_deadline) => {
        send_ws(&mut ws_tx, write_timeout, ServerWsMessage::Error { code: None, message: "Proof-of-work session expired".into() }).await?;
        return Ok(());
      }
      _ = async {
        if let Some((_, deadline)) = pending_submit {
          sleep_until(deadline).await;
        } else {
          std::future::pending::<()>().await;
        }
      } => {
        send_ws(&mut ws_tx, write_timeout, ServerWsMessage::Error { code: None, message: "Stratum pool share acceptance timed out".into() }).await?;
        return Ok(());
      }
      _ = async {
        if let Some(deadline) = next_keepalive {
          sleep_until(deadline).await;
        } else {
          std::future::pending::<()>().await;
        }
      } => {
        stratum.send_keepalive().await?;
        next_keepalive = keepalive.map(|interval| Instant::now() + interval);
      }
      browser = ws_rx.next() => {
        let Some(browser) = browser else {
          return Ok(());
        };

        let browser = browser?;
        if matches!(browser, Message::Close(_)) { return Ok(()); }
        let Message::Text(text) = browser else {
          continue;
        };

        let message: ClientWsMessage = serde_json::from_str(&text)?;

        match message {
          ClientWsMessage::Share { job_id, nonce, result } => {
            share_deadline = Instant::now() + state.cfg.pow.stratum_pool.share_idle_timeout;
            rejected += 1;
            if pending_submit.is_some() {
              send_ws(
                &mut ws_tx,
                write_timeout,
                ServerWsMessage::Rejected {
                  reason: "A share submission is already pending".to_string(),
                },
              ).await?;
              continue;
            }

            let submitted_share = (job_id.clone(), nonce.to_ascii_lowercase());
            if submitted.contains(&submitted_share) {
              send_ws(
                &mut ws_tx,
                write_timeout,
                ServerWsMessage::Rejected {
                  reason: "Share was already submitted".into(),
                },
              ).await?;
              send_ws(
                &mut ws_tx,
                write_timeout,
                messages::job(stratum.current_job.clone(), difficulty, state.cfg.pow.nonce_offset),
              ).await?;
              continue;
            }
            let eligible = stratum.recent_job(&job_id).is_some_and(|job| {
              PoolTarget::from_hex(&job.target).is_ok_and(|target| {
                hex::decode(&result).is_ok_and(|hash| {
                  hash_meets_difficulty(&hash, difficulty) && hash_meets_pool_target(&hash, target)
                })
              })
            });
            if !eligible {
              send_ws(&mut ws_tx, write_timeout, ServerWsMessage::Rejected {
                reason: "Share must meet the pool target and the required difficulty of a recent job".into(),
              }).await?;
              send_ws(
                &mut ws_tx,
                write_timeout,
                messages::job(stratum.current_job.clone(), difficulty, state.cfg.pow.nonce_offset),
              ).await?;
              continue;
            }
            if let Err(seconds) = state.limiter.check_global() {
              send_ws(&mut ws_tx, write_timeout, ServerWsMessage::Rejected { reason: format!("Proof quota exceeded; retry after {seconds} seconds") }).await?;
              continue;
            }
            let job = stratum.recent_job(&job_id).expect("Eligible recent job");
            if let Err(error) = state.pow.verify_pool_share(job, &nonce, &result,
              (Instant::now() + state.cfg.pow.stratum_pool.submit_timeout).min(session_deadline).min(share_deadline).into_std()).await {
              tracing::debug!(?error, "Share verification failed");
              send_ws(&mut ws_tx, write_timeout, ServerWsMessage::Rejected { reason: "Share hash verification failed".into() }).await?;
              send_ws(&mut ws_tx, write_timeout, messages::job(stratum.current_job.clone(), difficulty, state.cfg.pow.nonce_offset)).await?;
              continue;
            }
            rejected -= 1;
            let request_id = stratum.submit_share(&job_id, &nonce, &result).await?;
            submitted.push_back(submitted_share);
            if submitted.len() > SUBMITTED_SHARES {
              submitted.pop_front();
            }
            pending_submit = Some((request_id, Instant::now() + state.cfg.pow.stratum_pool.submit_timeout));
          }
        }
      }

      event = stratum.read_event() => {
        let event = event?;

        match event {
          StratumEvent::Job(job) => {
            // Submissions remain pending until the pool responds, even during job rotation.
            send_ws(
              &mut ws_tx,
              write_timeout,
              messages::job(job,difficulty,state.cfg.pow.nonce_offset),
            ).await?;
          }

          StratumEvent::Response { id, accepted, error } => {
            if !pending_submit.is_some_and(|(pending_id, _)| pending_id == id) {
              continue;
            }

            pending_submit = None;

            if accepted {
              let receipt = state.pow.issue_stratum_pool_receipt(difficulty, host.clone())?;
              send_ws(&mut ws_tx, write_timeout, ServerWsMessage::Accepted { receipt }).await?;
              return Ok(());
            }

            rejected += 1;
            send_ws(
              &mut ws_tx,
              write_timeout,
              ServerWsMessage::Rejected {
                reason: error
                  .unwrap_or_else(|| "Stratum pool rejected the share".to_string()),
              },
            )
            .await?;

            send_ws(
              &mut ws_tx,
              write_timeout,
              messages::job(stratum.current_job.clone(),difficulty,state.cfg.pow.nonce_offset),
            )
            .await?;
          }
        }
      }
    }
  }
}

async fn send_ws(
  sink: &mut futures_util::stream::SplitSink<WebSocket, Message>,
  write_timeout: Duration,
  message: ServerWsMessage,
) -> Result<()> {
  tokio::time::timeout(
    write_timeout,
    sink.send(Message::Text(serde_json::to_string(&message)?.into())),
  )
  .await
  .map_err(|_| anyhow!("Browser WebSocket write timed out"))??;
  Ok(())
}
