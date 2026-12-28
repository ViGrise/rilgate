use crate::defaults;
use rilgate_web::config::{LogoConfig, ResponseConfig, TemplateConfig, WatchConfig};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Site {
  pub name: String,
  pub url: String,
  pub brand_id: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub base_path: Option<String>,
  pub stylesheet: String,
  pub logo: LogoConfig,
  pub content_security_policy: rilgate_web::csp::ContentSecurityPolicy,
  pub resources: Resources,
  pub templates: TemplateConfig,
  pub responses: ResponseConfig,
  pub i18n: I18n,
  pub open_graph: OpenGraph,
}
impl Default for Site {
  fn default() -> Self {
    Self {
      name: rilgate_web::defaults::DEFAULT_SITE_NAME.into(),
      url: rilgate_web::defaults::DEFAULT_SITE_URL.into(),
      brand_id: rilgate_web::defaults::DEFAULT_BRAND_ID.into(),
      base_path: None,
      stylesheet: rilgate_web::defaults::DEFAULT_STYLESHEET.into(),
      logo: LogoConfig::default(),
      content_security_policy: Default::default(),
      resources: Resources::default(),
      templates: TemplateConfig::default(),
      responses: ResponseConfig::default(),
      i18n: I18n::default(),
      open_graph: OpenGraph::default(),
    }
  }
}
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Resources {
  pub directory: Option<PathBuf>,
  pub seed: Seed,
  pub watch: WatchConfig,
}
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Seed {
  Never,
  #[default]
  IfEmpty,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct I18n {
  pub default: String,
  pub supported: Vec<String>,
  pub strict: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub cookie: Option<String>,
}
impl Default for I18n {
  fn default() -> Self {
    Self {
      default: rilgate_web::defaults::DEFAULT_LOCALE.into(),
      supported: vec![],
      strict: false,
      cookie: None,
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct OpenGraph {
  pub enabled: bool,
  pub ttl: super::value::Time,
  pub negative_ttl: super::value::Time,
  pub timeout: super::value::Time,
  pub max_entries: u64,
  pub fetch_timeout: super::value::Time,
  pub max_concurrent_fetches: usize,
  pub max_page_size: super::value::Size,
  pub max_redirects: usize,
  pub max_tags: usize,
  pub include_query: bool,
  pub tags: OpenGraphTags,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub when: Option<rilgate_policy::policy::schema::Condition>,
  #[serde(deserialize_with = "lowercase_headers")]
  pub request_headers: std::collections::BTreeMap<String, String>,
  #[serde(rename = "override")]
  pub overrides: std::collections::BTreeMap<String, String>,
}
impl Default for OpenGraph {
  fn default() -> Self {
    Self {
      enabled: false,
      ttl: super::value::Time(defaults::DEFAULT_OPEN_GRAPH_TTL),
      negative_ttl: super::value::Time(defaults::DEFAULT_OPEN_GRAPH_NEGATIVE_TTL),
      timeout: super::value::Time(defaults::DEFAULT_OPEN_GRAPH_TIMEOUT),
      max_entries: defaults::DEFAULT_OPEN_GRAPH_MAX_ENTRIES,
      fetch_timeout: super::value::Time(defaults::DEFAULT_OPEN_GRAPH_FETCH_TIMEOUT),
      max_concurrent_fetches: defaults::DEFAULT_OPEN_GRAPH_MAX_CONCURRENT_FETCHES,
      max_page_size: super::value::Size(defaults::DEFAULT_OPEN_GRAPH_MAX_PAGE_BYTES),
      max_redirects: defaults::DEFAULT_OPEN_GRAPH_MAX_REDIRECTS,
      max_tags: defaults::DEFAULT_OPEN_GRAPH_MAX_TAGS,
      include_query: false,
      tags: OpenGraphTags::default(),
      when: None,
      request_headers: [
        (
          "user-agent".into(),
          defaults::DEFAULT_OPEN_GRAPH_USER_AGENT.into(),
        ),
        ("x-forwarded-host".into(), "{host}".into()),
        ("x-forwarded-proto".into(), "https".into()),
      ]
      .into(),
      overrides: Default::default(),
    }
  }
}
fn lowercase_headers<'de, D: serde::Deserializer<'de>>(
  deserializer: D,
) -> Result<std::collections::BTreeMap<String, String>, D::Error> {
  let headers = std::collections::BTreeMap::<String, String>::deserialize(deserializer)?;
  let mut normalized = std::collections::BTreeMap::new();
  for (name, value) in headers {
    let name = name.to_ascii_lowercase();
    if normalized.insert(name.clone(), value).is_some() {
      return Err(serde::de::Error::custom(format!(
        "site.open_graph.request_headers.{name}: duplicate header"
      )));
    }
  }
  Ok(normalized)
}
impl OpenGraph {
  pub fn resolve(&self) -> anyhow::Result<crate::OpenGraphConfig> {
    let config = crate::OpenGraphConfig {
      enabled: self.enabled,
      ttl: self.ttl.0,
      negative_ttl: self.negative_ttl.0,
      timeout: self.timeout.0,
      max_entries: self.max_entries,
      fetch_timeout: self.fetch_timeout.0,
      max_concurrent_fetches: self.max_concurrent_fetches,
      max_page_bytes: self.max_page_size.0,
      max_redirects: self.max_redirects,
      max_tags: self.max_tags,
      include_query: self.include_query,
      tags: self.tags.clone(),
      when: self.when.clone(),
      request_headers: self.request_headers.clone(),
      overrides: self.overrides.clone(),
    };
    config.validate()?;
    Ok(config)
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct OpenGraphTags {
  #[serde(deserialize_with = "lowercase_tags")]
  pub prefixes: Vec<String>,
  #[serde(deserialize_with = "lowercase_tags")]
  pub names: Vec<String>,
}
impl Default for OpenGraphTags {
  fn default() -> Self {
    Self {
      prefixes: defaults::DEFAULT_OPEN_GRAPH_TAG_PREFIXES
        .map(str::to_owned)
        .into(),
      names: defaults::DEFAULT_OPEN_GRAPH_TAG_NAMES
        .map(str::to_owned)
        .into(),
    }
  }
}
fn lowercase_tags<'de, D: serde::Deserializer<'de>>(
  deserializer: D,
) -> Result<Vec<String>, D::Error> {
  Vec::<String>::deserialize(deserializer).map(|values| {
    values
      .into_iter()
      .map(|value| value.to_ascii_lowercase())
      .collect()
  })
}
impl OpenGraphTags {
  pub fn matches(&self, name: &str) -> bool {
    self.prefixes.iter().any(|prefix| name.starts_with(prefix))
      || self.names.iter().any(|value| value == name)
  }
  pub fn validate(&self) -> anyhow::Result<()> {
    use anyhow::ensure;
    ensure!(
      !self.prefixes.is_empty() || !self.names.is_empty(),
      "site.open_graph.tags: prefixes and names cannot both be empty"
    );
    for (label, entries, limit) in [("prefixes", &self.prefixes, 16), ("names", &self.names, 32)] {
      let path = format!("site.open_graph.tags.{label}");
      ensure!(
        entries.len() <= limit,
        "{path}: expected at most {limit} entries"
      );
      let mut unique = std::collections::BTreeSet::new();
      for (index, entry) in entries.iter().enumerate() {
        ensure!(
          (1..=64).contains(&entry.len())
            && entry.bytes().all(|byte| byte.is_ascii_lowercase()
              || byte.is_ascii_digit()
              || matches!(byte, b':' | b'_' | b'.' | b'-')),
          "{path}[{index}]: expected 1 to 64 bytes of a-z, 0-9, :, _, . and -"
        );
        ensure!(unique.insert(entry), "{path}[{index}]: duplicate entry");
      }
    }
    Ok(())
  }
}
