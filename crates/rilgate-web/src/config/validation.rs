use super::WebConfig;
use anyhow::{Context, Result, ensure};
use std::time::Duration;
pub fn valid_cookie_name(name: &str) -> bool {
  !name.is_empty()
    && name
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Accepts a path under static resources or an absolute HTTP/HTTPS URL.
fn validate_asset(setting: &str, value: &str) -> Result<()> {
  let Ok(url) = url::Url::parse(value) else {
    return crate::resources::loader::logical_path(value).with_context(|| setting.to_owned());
  };
  ensure!(
    matches!(url.scheme(), "http" | "https")
      && url.host_str().is_some()
      && url.username().is_empty()
      && url.password().is_none(),
    "{setting}: expected an HTTP or HTTPS URL without credentials"
  );
  Ok(())
}

impl WebConfig {
  pub fn validate(&self) -> Result<()> {
    self.responses.validate()?;
    self.content_security_policy.validate()?;
    ensure!(
      !self.name.trim().is_empty() && !self.name.chars().any(char::is_control),
      "site.name must contain visible text without control characters"
    );
    ensure!(
      (1..=32).contains(&self.brand_id.len())
        && self.brand_id.as_bytes()[0].is_ascii_lowercase()
        && self
          .brand_id
          .bytes()
          .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !self.brand_id.ends_with('-'),
      "site.brand_id: expected 1 to 32 lowercase letters, digits or hyphens, starting with a letter and not ending with a hyphen"
    );
    let url =
      url::Url::parse(&self.website_url).context("site.url: expected an HTTP or HTTPS URL")?;
    ensure!(
      matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none(),
      "site.url must be HTTP or HTTPS without credentials"
    );
    ensure!(
      self.base_path.starts_with('/')
        && self.base_path != "/"
        && !self.base_path.ends_with('/')
        && !self.base_path.split('/').any(|p| p == "." || p == "..")
        && !self
          .base_path
          .chars()
          .any(|c| c.is_control()
            || matches!(c, '"' | '\'' | '<' | '>' | '\\' | '?' | '#' | '{' | '}')),
      "site.base_path must be a safe non-root URL path without a trailing slash"
    );
    validate_asset("site.stylesheet", &self.stylesheet_path)?;
    for (setting, image) in self.logo.images() {
      validate_asset(setting, image)?;
      ensure!(
        !image.contains(|c: char| c.is_whitespace() || c.is_control() || c == ','),
        "{setting}: expected a path or URL without whitespace or commas"
      );
    }
    ensure!(
      self.logo.image.is_some() || self.logo.dark_image.is_none(),
      "site.logo.dark_image: site.logo.image is required"
    );
    ensure!(
      self
        .logo
        .alt
        .as_ref()
        .is_none_or(|alt| !alt.chars().any(char::is_control)),
      "site.logo.alt: control characters are forbidden"
    );
    ensure!(
      self.root.as_ref().is_none_or(|p| !p.as_os_str().is_empty()),
      "site.resources.directory cannot be empty"
    );
    ensure!(
      self.templates.cache,
      "site.templates.cache must be enabled; templates are memory-backed"
    );
    ensure!(
      (1..=256).contains(&self.templates.recursion_limit) && self.templates.fuel > 0,
      "site.templates.recursion_limit and site.templates.fuel: limits must be positive and bounded"
    );
    ensure!(
      !self.watch.debounce.is_zero() && self.watch.debounce <= Duration::from_secs(60),
      "site.resources.watch.debounce must be between 1ns and 60s"
    );
    ensure!(
      valid_cookie_name(&self.i18n.language_cookie_name),
      "site.i18n.cookie must be an HTTP token"
    );
    crate::i18n::locale::normalize(&self.i18n.default_locale).context("site.i18n.default")?;
    // Whether the default locale is actually served depends on the translation
    // files, so WebSnapshot::build checks that once the loaded set is known.
    for (index, tag) in self.i18n.supported_locales.iter().enumerate() {
      crate::i18n::locale::normalize(tag)
        .with_context(|| format!("site.i18n.supported[{index}]"))?;
    }
    Ok(())
  }
}
