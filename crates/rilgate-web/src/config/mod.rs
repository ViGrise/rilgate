mod responses;
mod validation;
use crate::defaults;
pub use responses::{ResponseConfig, ResponseFormat};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};
pub use validation::valid_cookie_name;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct WebConfig {
  pub content_security_policy: crate::csp::ContentSecurityPolicy,
  #[serde(skip)]
  pub development: bool,
  pub name: String,
  pub brand_id: String,
  pub website_url: String,
  pub base_path: String,
  pub stylesheet_path: String,
  pub logo: LogoConfig,
  pub root: Option<PathBuf>,
  pub seed: SeedConfig,
  pub watch: WatchConfig,
  pub templates: TemplateConfig,
  pub responses: ResponseConfig,
  pub i18n: I18nConfig,
}

impl Default for WebConfig {
  fn default() -> Self {
    Self {
      content_security_policy: crate::csp::ContentSecurityPolicy::default(),
      development: false,
      name: defaults::DEFAULT_SITE_NAME.into(),
      brand_id: defaults::DEFAULT_BRAND_ID.into(),
      website_url: defaults::DEFAULT_SITE_URL.into(),
      base_path: format!("/.well-known/{}", defaults::DEFAULT_BRAND_ID),
      stylesheet_path: defaults::DEFAULT_STYLESHEET.into(),
      logo: LogoConfig::default(),
      root: None,
      seed: SeedConfig::default(),
      watch: WatchConfig::default(),
      templates: TemplateConfig::default(),
      responses: ResponseConfig::default(),
      i18n: I18nConfig::default(),
    }
  }
}

/// The logo above the heading of every page. Each value is a path under static resources or an
/// absolute HTTP/HTTPS URL.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogoConfig {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub image: Option<String>,
  /// Replaces `image` when the browser asks for a dark color scheme.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub dark_image: Option<String>,
  /// The text alternative. The name of the site when it is absent.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub alt: Option<String>,
}
impl LogoConfig {
  /// The logo of the embedded pages, which have no files of the operator. Without the main
  /// image there is no logo.
  pub(crate) fn without_files(&self) -> Self {
    let external =
      |image: &Option<String>| image.clone().filter(|image| url::Url::parse(image).is_ok());
    let image = external(&self.image);
    Self {
      dark_image: image.as_ref().and_then(|_| external(&self.dark_image)),
      image,
      alt: self.alt.clone(),
    }
  }

  pub(crate) fn images(&self) -> impl Iterator<Item = (&'static str, &str)> {
    [
      ("site.logo.image", &self.image),
      ("site.logo.dark_image", &self.dark_image),
    ]
    .into_iter()
    .filter_map(|(setting, image)| Some((setting, image.as_deref()?)))
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SeedConfig {
  pub empty_directory: bool,
}
impl Default for SeedConfig {
  fn default() -> Self {
    Self {
      empty_directory: true,
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct WatchConfig {
  pub enabled: bool,
  #[serde(with = "rilgate_core::duration")]
  pub debounce: Duration,
}
impl Default for WatchConfig {
  fn default() -> Self {
    Self {
      enabled: false,
      debounce: defaults::DEFAULT_WATCH_DEBOUNCE,
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct TemplateConfig {
  pub cache: bool,
  pub strict: bool,
  pub recursion_limit: usize,
  pub fuel: u64,
}
impl Default for TemplateConfig {
  fn default() -> Self {
    Self {
      cache: true,
      strict: true,
      recursion_limit: defaults::DEFAULT_TEMPLATE_RECURSION_LIMIT,
      fuel: defaults::DEFAULT_TEMPLATE_FUEL,
    }
  }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct I18nConfig {
  pub default_locale: String,
  /// Locales to offer, restricting what the translation files provide.
  ///
  /// Empty means every locale that has a translation file, so adding
  /// `web/i18n/vi.json` is enough to offer Vietnamese.
  pub supported_locales: Vec<String>,
  pub strict: bool,
  pub language_cookie_name: String,
}
impl Default for I18nConfig {
  fn default() -> Self {
    Self {
      default_locale: defaults::DEFAULT_LOCALE.into(),
      supported_locales: vec![],
      strict: false,
      language_cookie_name: format!("{}_lang", defaults::DEFAULT_BRAND_ID),
    }
  }
}
