use crate::config::WebConfig;
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize)]
pub struct PublicRilgateInfo {
  pub name: String,
  pub brand_id: String,
  pub version: &'static str,
  pub website_url: String,
  pub docs_url: String,
  pub base_path: String,
  pub static_url: String,
  pub stylesheet_url: String,
  /// Absent when no logo is configured.
  pub logo_url: Option<String>,
  pub logo_dark_url: Option<String>,
  pub logo_alt: String,
}
impl PublicRilgateInfo {
  pub fn new(config: &WebConfig, asset_revision: &str) -> Self {
    let static_url = format!("{}/static/v-{asset_revision}", config.base_path);
    let asset_url = |path: &str| {
      if url::Url::parse(path).is_ok() {
        path.to_owned()
      } else {
        format!("{static_url}/{path}")
      }
    };
    Self {
      name: config.name.clone(),
      brand_id: config.brand_id.clone(),
      version: env!("CARGO_PKG_VERSION"),
      website_url: config.website_url.clone(),
      docs_url: config.website_url.clone(),
      base_path: config.base_path.clone(),
      stylesheet_url: asset_url(&config.stylesheet_path),
      logo_url: config.logo.image.as_deref().map(asset_url),
      logo_dark_url: config.logo.dark_image.as_deref().map(asset_url),
      logo_alt: config
        .logo
        .alt
        .clone()
        .unwrap_or_else(|| config.name.clone()),
      static_url,
    }
  }
}
#[derive(Debug, Clone, Serialize)]
pub struct OpenGraphTag {
  pub attribute: &'static str,
  pub name: String,
  pub content: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct PageInfo {
  pub open_graph: Vec<OpenGraphTag>,
  pub title: String,
  pub description: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct PublicChallengeInfo {
  pub method: String,
  pub hook: Option<serde_json::Value>,
  pub url: String,
  pub embedded: bool,
  /// The visitor already holds every step this challenge asks for; the page reports it at once.
  pub verified: bool,
  /// Seconds until the proof API quota allows this client again; the page waits them out.
  pub retry_after: Option<u64>,
  pub step: usize,
  pub steps: usize,
  pub id: String,
  pub token: String,
  pub algorithm: String,
  pub difficulty: Option<u64>,
  pub expires_at: Option<i64>,
  pub expires_in: Option<u64>,
  pub solver_module_url: String,
  /// Target of the hidden honeypot link. Empty when the honeypot is off.
  pub honeypot_url: String,
}
impl Default for PublicChallengeInfo {
  fn default() -> Self {
    Self {
      url: String::new(),
      embedded: false,
      verified: false,
      retry_after: None,
      method: "pow".into(),
      hook: None,
      step: 1,
      steps: 1,
      id: String::new(),
      token: String::new(),
      algorithm: "fast".into(),
      difficulty: None,
      expires_at: None,
      expires_in: None,
      solver_module_url: String::new(),
      honeypot_url: String::new(),
    }
  }
}
#[derive(Debug, Clone, Serialize)]
pub struct TemplateContext {
  /// Shared, because it is derived from configuration once per snapshot.
  pub rilgate: Arc<PublicRilgateInfo>,
  pub page: PageInfo,
  pub challenge: PublicChallengeInfo,
}
