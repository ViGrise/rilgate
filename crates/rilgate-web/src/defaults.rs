//! Default values of the settings that this crate defines.
use std::time::Duration;

// site
pub const DEFAULT_SITE_NAME: &str = "Rilgate";
pub const DEFAULT_BRAND_ID: &str = "rilgate";
pub const DEFAULT_SITE_URL: &str = "https://rilgate.com";
pub const DEFAULT_STYLESHEET: &str = "css/rilgate.css";

// site.i18n
pub const DEFAULT_LOCALE: &str = "en";

// site.resources.watch
pub const DEFAULT_WATCH_DEBOUNCE: Duration = Duration::from_millis(300);

// site.templates
pub const DEFAULT_TEMPLATE_RECURSION_LIMIT: usize = 64;
pub const DEFAULT_TEMPLATE_FUEL: u64 = 50_000;

// site.responses
pub const DEFAULT_CHALLENGE_STATUS: http::StatusCode = http::StatusCode::OK;
pub const DEFAULT_DENY_STATUS: http::StatusCode = http::StatusCode::OK;
