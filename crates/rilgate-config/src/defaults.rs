//! Default values of the settings, in the order of the configuration file.
//!
//! A `DEFAULT_*` constant is the value of a setting that the operator leaves out. A limit that no
//! setting changes is named `MAX_*` or `MIN_*` and stands beside the code that it protects.
use std::time::Duration;

// server
pub const DEFAULT_LISTEN: &str = ":8080";
pub const DEFAULT_MAX_CONNECTIONS: usize = 1024;
pub const DEFAULT_MAX_CONNECTIONS_PER_CLIENT: usize = 64;
pub const DEFAULT_MAX_REQUESTS: usize = 512;
pub const DEFAULT_H2_MAX_STREAMS: u32 = 64;
pub const DEFAULT_HEADER_TIMEOUT: Duration = Duration::from_secs(10);
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_WEBSOCKET_WRITE_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_BACKLOG: u32 = 1024;

// server.operations
pub const DEFAULT_OPERATIONS_BASE_PATH: &str = "/api";
pub const DEFAULT_READINESS_TIMEOUT: Duration = Duration::from_secs(2);

// server.upstream
pub const DEFAULT_UPSTREAM_MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
pub const DEFAULT_UPSTREAM_CLIENT_IP_HEADERS: [&str; 3] =
  ["x-forwarded-for", "x-real-ip", "forwarded"];
pub const DEFAULT_UPSTREAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_UPSTREAM_READ_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_UPSTREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(90);
pub const DEFAULT_UPSTREAM_DNS_TTL: Duration = Duration::from_secs(60);

// security.auth
pub const DEFAULT_AUTH_TTL: Duration = Duration::from_secs(21_600);

// site.open_graph
pub const DEFAULT_OPEN_GRAPH_TTL: Duration = Duration::from_secs(86_400);
pub const DEFAULT_OPEN_GRAPH_NEGATIVE_TTL: Duration = Duration::from_secs(300);
pub const DEFAULT_OPEN_GRAPH_TIMEOUT: Duration = Duration::from_secs(2);
pub const DEFAULT_OPEN_GRAPH_MAX_ENTRIES: u64 = 10_000;
pub const DEFAULT_OPEN_GRAPH_FETCH_TIMEOUT: Duration = Duration::from_secs(10);
pub const DEFAULT_OPEN_GRAPH_MAX_CONCURRENT_FETCHES: usize = 16;
pub const DEFAULT_OPEN_GRAPH_MAX_PAGE_BYTES: usize = 512 * 1024;
pub const DEFAULT_OPEN_GRAPH_MAX_REDIRECTS: usize = 3;
pub const DEFAULT_OPEN_GRAPH_MAX_TAGS: usize = 32;
pub const DEFAULT_OPEN_GRAPH_USER_AGENT: &str = "Rilgate-OpenGraph/1.0";
pub const DEFAULT_OPEN_GRAPH_TAG_PREFIXES: [&str; 3] = ["og:", "twitter:", "fediverse:"];
pub const DEFAULT_OPEN_GRAPH_TAG_NAMES: [&str; 3] = ["description", "keywords", "author"];

// pow.challenge
pub const DEFAULT_CHALLENGE_TTL: Duration = Duration::from_secs(60);
pub const DEFAULT_RECEIPT_TTL: Duration = Duration::from_secs(30);

// pow.rate_limit
pub const DEFAULT_RATE_LIMIT_MAX_CLIENTS: usize = 4096;
pub const DEFAULT_RATE_LIMIT_CLIENT_BURST: u32 = 10;
pub const DEFAULT_RATE_LIMIT_CLIENT_REFILL_PER_SECOND: f64 = 0.1;
pub const DEFAULT_RATE_LIMIT_CLIENT_IPV6_PREFIX: u8 = 64;
pub const DEFAULT_RATE_LIMIT_GLOBAL_BURST: u32 = 64;
pub const DEFAULT_RATE_LIMIT_GLOBAL_REFILL_PER_SECOND: f64 = 16.0;

// pow.algorithms.refresh
pub const DEFAULT_REFRESH_MAX_SECONDS: u64 = 10;

// pow.algorithms.randomx
pub const DEFAULT_RANDOMX_CHALLENGE_TTL: Duration = Duration::from_secs(3600);
pub const DEFAULT_RANDOMX_NONCE_OFFSET: usize = 39;
pub const DEFAULT_RANDOMX_VERIFIER_QUEUE: usize = 8;
pub const DEFAULT_RANDOMX_CACHE_IDLE_TIMEOUT: Duration = Duration::from_secs(1800);
pub const DEFAULT_RANDOMX_BASE_DIFFICULTY: u64 = 1000;
pub const DEFAULT_RANDOMX_MAX_DIFFICULTY: u64 = 32_000;
pub const DEFAULT_RANDOMX_SCORE_STEP: i32 = 10;
pub const DEFAULT_RANDOMX_SOLVER_MODULE: &str = "/static/js/solvers/randomx/solver.js";
pub const DEFAULT_RANDOMX_BROWSER_WORKERS: u8 = 8;

// pow.algorithms.randomx.verify.remote
pub const DEFAULT_REMOTE_VERIFIER_TIMEOUT: Duration = Duration::from_secs(2);

// pow.algorithms.randomx.serve
pub const DEFAULT_VERIFIER_WORKERS: usize = 1;
pub const DEFAULT_VERIFIER_QUEUE: usize = 64;
pub const DEFAULT_VERIFIER_MAX_CONNECTIONS: usize = 256;

// pow.algorithms.hashwx
pub const DEFAULT_HASHWX_NONCES_PER_SEED: u32 = 65_536;
pub const DEFAULT_HASHWX_BASE_DIFFICULTY: u64 = 610_000;
pub const DEFAULT_HASHWX_SCORE_STEP: i32 = 10;
pub const DEFAULT_HASHWX_MAX_DIFFICULTY: u64 = 2_440_000;

// pow.stratum_pool
pub const DEFAULT_POOL_NAME: &str = "default";
pub const DEFAULT_POOL_ADDRESS: &str = "127.0.0.1:3333";
pub const DEFAULT_POOL_AGENT: &str = concat!("rilgate/", env!("CARGO_PKG_VERSION"));
pub const DEFAULT_POOL_LOGIN_USER: &str = "x+{difficulty}";
pub const DEFAULT_POOL_LOGIN_PASSWORD: &str = "x";
pub const DEFAULT_POOL_FAILOVER_TIMEOUT: Duration = Duration::from_secs(15);
pub const DEFAULT_POOL_FAILOVER_COOLDOWN: Duration = Duration::from_secs(30);
pub const DEFAULT_POOL_JOB_ATTEMPTS: usize = 2;
pub const DEFAULT_POOL_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(60);
pub const DEFAULT_POOL_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_POOL_SUBMIT_TIMEOUT: Duration = Duration::from_secs(20);
pub const DEFAULT_POOL_MAX_SESSIONS: usize = 64;
pub const DEFAULT_POOL_MAX_SESSIONS_PER_CLIENT: usize = 4;
pub const DEFAULT_POOL_MAX_REJECTED_SHARES: usize = 4;
pub const DEFAULT_POOL_MAX_JOB_SESSIONS: usize = 16;
pub const DEFAULT_POOL_SHARE_IDLE_TIMEOUT: Duration = Duration::from_secs(300);
pub const DEFAULT_POOL_SESSION_TTL: Duration = Duration::from_secs(900);
pub const DEFAULT_POOL_JOB_SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

// challenge_hooks
pub const DEFAULT_HOOK_ATTEMPTS: u32 = 3;
pub const DEFAULT_HOOK_RETRY_BACKOFF: Duration = Duration::from_millis(200);
pub const DEFAULT_HOOK_FAILURES_UNTIL_UNAVAILABLE: u32 = 3;
pub const DEFAULT_HOOK_RECHECK_INTERVAL: Duration = Duration::from_secs(30);
