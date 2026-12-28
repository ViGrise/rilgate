mod common;
use rilgate_challenge::authorization::domains::AuthDomains;
use rilgate_crypto::token::{self as crypto, TokenPurpose};
use rilgate_gateway::config::{PowAlgorithm, PowVerification};
use rilgate_protocol::claims::ReceiptClaims;
use rilgate_test_utils::gateway as app;
use std::{
  sync::Arc,
  time::{SystemTime, UNIX_EPOCH},
};
use tokio::net::TcpListener;

struct Fixture {
  client: reqwest::Client,
  signing_key: String,
  gateway: app::TestGateway,
  upstream: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
  fn drop(&mut self) {
    self.upstream.abort();
  }
}

async fn fixture(domains: &[&str]) -> Fixture {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let mut cfg = common::config();
  let config = Arc::get_mut(&mut cfg).unwrap();
  config.upstream.url = format!("http://{}", listener.local_addr().unwrap());
  config.pow.auth_domains = AuthDomains(domains.iter().map(|&domain| domain.into()).collect());
  let signing_key = config.pow.signing_key.expose().to_owned();
  let upstream = tokio::spawn(async move {
    let router = axum::Router::new().fallback(|headers: http::HeaderMap| async move {
      format!("upstream saw cookies: {:?}", headers.get("cookie"))
    });
    axum::serve(listener, router).await.unwrap();
  });
  Fixture {
    client: reqwest::Client::new(),
    signing_key,
    gateway: app::router(cfg).await.unwrap(),
    upstream,
  }
}

impl Fixture {
  /// The `Set-Cookie` of a solved challenge on `host`.
  async fn solve(&self, host: &str, cookie: &str) -> String {
    let now = SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .unwrap()
      .as_secs() as i64;
    let receipt = crypto::sign_json(
      &ReceiptClaims {
        host: host.into(),
        v: 1,
        challenge_id: "proof".into(),
        algorithm: PowAlgorithm::Fast,
        difficulty: 1,
        verification: PowVerification::Gateway,
        issued_at: now,
        expires_at: now + 30,
      },
      self.signing_key.as_bytes(),
      TokenPurpose::Receipt,
    )
    .unwrap();
    let response = self
      .client
      .post(format!(
        "http://{}/.well-known/test-pow/api/exchange",
        self.gateway.address()
      ))
      .header("host", host)
      .header("cookie", cookie)
      .header("content-type", "application/json")
      .body(serde_json::json!({ "receipt": receipt }).to_string())
      .send()
      .await
      .unwrap();
    assert_eq!(response.status(), 200);
    response.headers()["set-cookie"].to_str().unwrap().into()
  }

  /// What the upstream answers to `host`, or `None` when the gateway challenges.
  async fn open(&self, host: &str, cookie: &str) -> Option<String> {
    let response = self
      .client
      .get(format!("http://{}/protected", self.gateway.address()))
      .header("host", host)
      .header("cookie", cookie)
      .send()
      .await
      .unwrap();
    let body = response.text().await.unwrap();
    body.starts_with("upstream saw").then_some(body)
  }
}

fn pair(set_cookie: &str) -> &str {
  set_cookie.split(';').next().unwrap()
}

#[tokio::test]
async fn one_challenge_opens_every_host_of_a_shared_domain_and_no_other() {
  let gateway = fixture(&["example.test"]).await;
  let set_cookie = gateway.solve("drive.example.test", "").await;
  assert!(
    set_cookie.contains("; Domain=example.test;"),
    "{set_cookie}"
  );
  let cookie = pair(&set_cookie);
  for host in [
    "drive.example.test",
    "example.test",
    "platform.example.test:8443",
  ] {
    assert!(gateway.open(host, cookie).await.is_some(), "{host}");
  }
  for host in ["other.test", "notexample.test", "example.test.evil.test"] {
    assert!(gateway.open(host, cookie).await.is_none(), "{host}");
  }
}

#[tokio::test]
async fn a_host_outside_of_the_shared_domains_keeps_a_cookie_of_its_own() {
  let gateway = fixture(&["example.test"]).await;
  let set_cookie = gateway.solve("app.other.test", "").await;
  assert!(!set_cookie.contains("Domain"), "{set_cookie}");
  assert!(
    gateway
      .open("app.other.test", pair(&set_cookie))
      .await
      .is_some()
  );
  assert!(
    gateway
      .open("www.other.test", pair(&set_cookie))
      .await
      .is_none()
  );
  assert!(
    gateway
      .open("app.example.test", pair(&set_cookie))
      .await
      .is_none()
  );
}

#[tokio::test]
async fn sites_of_one_gateway_share_a_cookie_only_inside_their_own_domain() {
  let gateway = fixture(&["example.test", "shop.test"]).await;
  let example = gateway.solve("app.example.test", "").await;
  let shop = gateway.solve("www.shop.test", "").await;
  assert!(shop.contains("; Domain=shop.test;"), "{shop}");
  for (cookie, open, closed) in [
    (&example, "docs.example.test", "www.shop.test"),
    (&shop, "shop.test", "app.example.test"),
  ] {
    assert!(gateway.open(open, pair(cookie)).await.is_some(), "{open}");
    assert!(
      gateway.open(closed, pair(cookie)).await.is_none(),
      "{closed}"
    );
    assert!(gateway.open("single.test", pair(cookie)).await.is_none());
  }
}

#[tokio::test]
async fn an_older_cookie_of_the_host_does_not_hide_the_one_of_the_domain() {
  let alone = fixture(&[]).await;
  let host_cookie = alone.solve("drive.example.test", "").await;
  let gateway = fixture(&["example.test"]).await;
  let old = pair(&host_cookie);
  assert!(gateway.open("drive.example.test", old).await.is_none());

  let set_cookie = gateway.solve("drive.example.test", old).await;
  let new = pair(&set_cookie);
  for cookies in [
    format!("{old}; {new}; lang=en"),
    format!("{new}; {old}; lang=en"),
  ] {
    let seen = gateway.open("drive.example.test", &cookies).await.unwrap();
    assert!(seen.ends_with(r#"Some("lang=en")"#), "{seen}");
  }
}
