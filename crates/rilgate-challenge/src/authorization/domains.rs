use serde::{Deserialize, Serialize};

/// Domains whose hosts share one access token and cookie. A host outside of them has its own.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct AuthDomains(pub Vec<String>);

impl AuthDomains {
  pub fn validate(&self) -> anyhow::Result<()> {
    for domain in &self.0 {
      anyhow::ensure!(
        is_shareable(domain),
        "security.auth.domains: {domain:?}: expected a lowercase domain of at least two labels, \
         without a wildcard, leading dot, port or address, such as example.com"
      );
    }
    Ok(())
  }

  /// The most specific domain that `host` equals or is below. A browser compares cookie
  /// domains without the port, and refuses the domain for a host with a trailing dot.
  pub fn shared_by(&self, host: &str) -> Option<&str> {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    self
      .0
      .iter()
      .filter(|domain| {
        name
          .strip_suffix(domain.as_str())
          .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
      })
      .max_by_key(|domain| domain.len())
      .map(String::as_str)
  }

  /// What a token for `host` is signed for: the host, or `*.` and the domain that shares it.
  pub(crate) fn scope(&self, host: &str) -> String {
    self
      .shared_by(host)
      .map_or_else(|| host.to_owned(), |domain| format!("*.{domain}"))
  }
}

fn is_shareable(domain: &str) -> bool {
  let labels: Vec<&str> = domain.split('.').collect();
  domain.len() <= 253
    && labels.len() >= 2
    && labels.iter().all(|label| {
      (1..=63).contains(&label.len())
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
          .bytes()
          .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    })
    && !labels
      .last()
      .is_some_and(|label| label.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn hosts_share_only_on_label_boundaries_and_with_the_most_specific_domain() {
    let domains = AuthDomains(vec!["example.com".into(), "team.example.com".into()]);
    for (host, shared) in [
      ("example.com", Some("example.com")),
      ("app.example.com", Some("example.com")),
      ("app.example.com:8443", Some("example.com")),
      ("team.example.com", Some("team.example.com")),
      ("a.team.example.com", Some("team.example.com")),
      ("notexample.com", None),
      ("example.com.evil.test", None),
      ("app.example.com.", None),
      ("[::1]:8080", None),
      ("", None),
    ] {
      assert_eq!(domains.shared_by(host), shared, "{host}");
    }
  }

  #[test]
  fn only_domains_that_a_cookie_can_name_are_accepted() {
    for domain in ["example.com", "a-1.example.co.uk", "xn--bcher-kva.example"] {
      AuthDomains(vec![domain.into()]).validate().unwrap();
    }
    for domain in [
      "",
      "com",
      "localhost",
      ".example.com",
      "*.example.com",
      "example.com.",
      "Example.com",
      "example.com:443",
      "https://example.com",
      "-a.example.com",
      "192.0.2.1",
      "example.com; Path=/x",
    ] {
      let error = AuthDomains(vec![domain.into()]).validate().unwrap_err();
      assert!(error.to_string().starts_with("security.auth.domains: "));
    }
  }
}
