//! Default values of the settings that this crate defines.
use std::time::Duration;

// signals.honeypot
pub const DEFAULT_HONEYPOT_TTL: Duration = Duration::from_secs(24 * 3600);
pub const DEFAULT_HONEYPOT_MAX_ENTRIES: usize = 65_536;

// signals.counters
pub const DEFAULT_COUNTER_MAX_ENTRIES: usize = 65_536;
pub const DEFAULT_COUNTER_IPV4_PREFIX: u8 = 32;
pub const DEFAULT_COUNTER_IPV6_PREFIX: u8 = 64;

// signals.dns
pub const DEFAULT_DNS_TIMEOUT: Duration = Duration::from_secs(1);
pub const DEFAULT_DNS_CACHE_TTL: Duration = Duration::from_secs(3600);
pub const DEFAULT_DNS_NEGATIVE_TTL: Duration = Duration::from_secs(600);
pub const DEFAULT_DNS_MAX_ENTRIES: usize = 65_536;

// policy.score.debug_header
pub const DEFAULT_DEBUG_HEADER: &str = "x-pow-weight";

// signals.feeds
pub const DEFAULT_FEED_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_FEED_FIRST_LOAD_RETRY: Duration = Duration::from_secs(15);
pub const DEFAULT_FEED_RETRY: Duration = Duration::from_secs(5 * 60);

// signals.host_load
pub const DEFAULT_HOST_LOAD_INTERVAL: Duration = Duration::from_secs(5);

// signals.ip_sets and signals.asn_sets
pub const DEFAULT_FEED_REFRESH: Duration = Duration::from_secs(24 * 3600);
pub const DEFAULT_FEED_MAX_STALE: Duration = Duration::from_secs(7 * 24 * 3600);

// signals.geoip
pub const DEFAULT_GEOIP_REFRESH: Duration = Duration::from_secs(24 * 3600);
pub const DEFAULT_GEOIP_MAX_STALE: Duration = Duration::from_secs(30 * 24 * 3600);
