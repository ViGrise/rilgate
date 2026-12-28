# Gateway behavior

## Internal namespace

Gateway APIs and static assets live below one reserved path configured in YAML.
Challenge, denied, and upstream error pages are rendered at the requested application
URL:

```yaml
site:
  base_path: "/.well-known/rilgate"
```

The default prefix derives from [`site.brand_id`](configuration.md#site), giving
these paths for `rilgate`:

```text
/.well-known/rilgate/api/client-config
/.well-known/rilgate/api/challenge
/.well-known/rilgate/api/verify
/.well-known/rilgate/api/exchange
/.well-known/rilgate/api/session
/.well-known/rilgate/api/ws
/.well-known/rilgate/static/js/challenge.bundle.js
/.well-known/rilgate/static/js/challenge.js
/.well-known/rilgate/static/js/solvers/fast/worker.js
/.well-known/rilgate/static/js/solvers/randomx/solver.js
/.well-known/rilgate/static/js/solvers/randomx/randomx-worker.js
/.well-known/rilgate/static/js/solvers/randomx/randomx_wasm.wasm
```

The challenge page loads the assembled classic `challenge.bundle.js`. Individual script routes
remain available. `/api/client-config` lists each algorithm with its `verification`
value, `gateway` or `pool_share`. See [verification modes](pow.md#verification-modes).
Operational routes such as `/api/health`, `/api/live`, `/api/ready` and `/api/metrics`
are served only on operations listeners, below `server.operations.base_path` instead of
`site.base_path`. Operations listeners return 404 for every other route. With the default
empty `server.operations.listen` list, operational routes are served nowhere. See
[loading and validation](configuration.md#loading-and-validation).

A browser that opens a public API URL as a page receives `303 See Other` to the same-host
page in its `Referer`, or to `/`. The application page then shows a challenge when it needs
one. Rilgate treats a GET or HEAD request as a page navigation when it has
`Sec-Fetch-Mode: navigate`, or when it has no `Sec-Fetch-Mode` and its `Accept` header
lists `text/html`. Scripts that call the APIs with `fetch` or `XMLHttpRequest` receive the
JSON responses. `/api/refresh` returns to the protected page in its token. See
[the refresh algorithm](pow.md#refresh---delay-without-javascript).

A change to `site.base_path` moves the APIs and assets. The prefix itself has no index page
and returns `404`.

Only the configured subtree is reserved. With the default configuration, paths such as:

```text
/.well-known/acme-challenge/...
/.well-known/security.txt
```

remain application routes governed by the configured policy because they are outside
`/.well-known/rilgate`. The balanced preset allows ACME paths. Unless a policy explicitly allows
them, other application paths need a valid proof.

Unknown paths below the configured gateway prefix are **never** proxied to the protected
application. Local responses carry `X-Content-Type-Options: nosniff`, and plain-text errors
use `Content-Type: text/plain; charset=utf-8`.

## Reverse proxy

Pingora serves API endpoints, static assets, proof WebSockets, challenge pages, and
application forwarding on one listener. No internal HTTP service or Unix socket is
required. Plaintext HTTP/1.1 and HTTP/2 prior knowledge are supported. Public TLS
termination can continue at the deployment reverse proxy.

Configure the protected application:

```yaml
server:
  upstream:
    url: "http://127.0.0.1:3000"
    preserve_host: true
    max_body_size: 16MiB
```

Normal application URLs stay unchanged.

Paths that need URL normalization return `400`. These are `.` or `..` segments,
their percent-encoded forms and `..;` forms, literal or percent-encoded backslashes,
and paths whose canonical form changes again when it is decoded a second time, such
as `/%4%44`. Paths longer
than 8 KiB return `414`. The upstream receives the path byte for byte. Policy conditions match its canonical form, with decoded
unreserved characters and `%2F` and collapsed `/`. Query strings do not affect this check.

For example:

```text
GET /
GET /login
GET /articles/123
```

Without a valid gateway cookie, the URL does not change:

```text
GET /articles/123
       |
       v
200 challenge HTML
served at /articles/123
```

The challenge page calls only the reserved gateway namespace:

```text
/.well-known/rilgate/api/...
/.well-known/rilgate/static/...
```

After the proof succeeds, the gateway sets the authentication cookie. Its name
defaults to `<brand_id>_auth` from [`site.brand_id`](configuration.md#site):

```text
Set-Cookie: rilgate_auth=...
       |
       v
location.reload()
       |
       v
GET /articles/123
       |
       v
upstream /articles/123
```

For browser HTML navigation, the application does not need to know about the challenge
URLs and the browser stays at the originally requested path.

For a `CHALLENGE` policy decision, unauthenticated HTML `GET` and `HEAD`
requests receive the challenge page in-place. Other methods return a plain `401`
when HTML is selected. JSON responses use `403` and a configurable body. Every
challenge response identifies the challenge with notification headers. Automatic
selection considers `Accept`, JSON request `Content-Type`, `X-Requested-With`, and configured API path prefixes.
See [AJAX and API integration](api-integration.md) for JSON templates and the same-origin iframe
completion protocol. Intercepted bodies are never buffered for automatic replay.

Application WebSocket upgrades receive the same policy and cookie checks as ordinary
requests. The dedicated proof WebSocket is handled locally.

The proxy streams request and response bodies. Requests are limited by `server.upstream.max_body_size`. It
removes standard hop-by-hop headers and headers named by `Connection` on both sides, and
retains the protocol fields required for accepted WebSocket upgrades.

Before a request reaches the upstream, Rilgate writes the resolved client address in the
headers of `server.upstream.client_ip_headers` and removes the access cookie. See
[client address and forwarding](configuration.md#client-address-and-forwarding). The same
rules apply to WebSocket upgrades.

Redirects are returned to the client. Upstream HTTP requests are never replayed. On
connection failure, another resolved address can be tried before the request is sent.
Literal IPv4 and IPv6 upstreams use their configured address directly. Hostname DNS
results are refreshed after 60 seconds. HTTPS upstreams use certificate and hostname
verification with upstream-host SNI, independently of `preserve_host`.

## Resource limits and failure handling

The native RandomX verifier uses one dedicated thread and a bounded queue. Requests
beyond `pow.algorithms.randomx.verifier_queue` receive `503` when the queue is full of
live requests. Before it rejects a request, a full queue removes work whose caller
disconnects or whose deadline passes. The worker also skips this work before hashing.
Seed changes release the old cache before allocation of another one.

Stratum pool connections share `pow.stratum_pool.sessions.max` slots across HTTP job fetches and WebSocket
sessions. Excess requests receive `503` before upgrade or login. WebSocket
sessions expire after `pow.stratum_pool.sessions.ttl`, and pending submissions expire after `pow.stratum_pool.timeout.submit`.

Job rotation does not discard an outstanding acceptance response. Shares must match the
current job and the selected difficulty before submission. Access still requires the
matching Stratum pool acceptance. Gateway clients send the nonce as a numeric hexadecimal
value. The Stratum adapter converts it to the little-endian byte encoding expected by
Stratum pool.

Challenge issuance keeps its Stratum sessions open in a pool of at most `pow.stratum_pool.job_sessions.max`. A
task owns each session and tracks job rotation while idle. Challenge issuance thus
reuses a connection.

It does not open a new one. Those sessions take permits from `sessions.max`, so
`job_sessions.max` must not exceed it and the remainder stays available to WebSocket sessions.
A session unused for `pow.stratum_pool.job_sessions.idle` is closed.

Incoming job notifications do not extend that deadline. The idle clock starts when the
initial job becomes available, so connection and login time does not consume it. With
`pow.stratum_pool.job_sessions.mode: per_challenge`, each challenge uses one connection within the shared `sessions.max` budget.
Zero is not a mode selector.

One pooled session per difficulty publishes its latest job to all matching issuance
requests. Concurrent requests share the initial connection and login. A read of an
initialized job does not reserve a session or need a task message. The background task
continuously tracks job rotation and reconnects on demand after a connection fails.
WebSocket acceptance sessions remain independent.

Size `job_sessions.max` for the number of active difficulties. Idle sessions for one
difficulty still occupy capacity that another difficulty can need. Requests that cannot
reuse a matching session or open another one return `503`. The health endpoint
exposes `pool.fetch_failures_total` and `pool.capacity_failures_total`. HTTP job-fetch warnings include these cumulative
counters and are emitted at most once per ten seconds per provider.

```yaml
server:
  upstream:
    timeout:
      connect: 5s
      read: 30s
pow:
  algorithms:
    randomx:
      verifier_queue: 8
  stratum_pool:
    address: 127.0.0.1:3333
    timeout:
      submit: 20s
    sessions:
      max: 64
      ttl: 15m
    job_sessions:
      mode: pooled
      max: 16
      idle: 1m
```

Upstream connect or read failures produce `502`, and upstream timeouts produce
`504` before response headers are sent. Oversized request bodies produce
`413`. Known oversized lengths are rejected before upstream contact.

For unknown lengths, the upstream can receive initial chunks before the limit is
exceeded. The excess chunk is rejected and the upload ends. Upstream handlers must treat
incomplete uploads as incomplete requests.

Uploads are never retried automatically. After streaming begins, a read timeout closes
the body because the status was already sent. PoW JSON requests are limited to 16 KiB
and their responses use `Cache-Control: no-store`. Stratum messages are limited to 64 KiB.

Connection header and idle deadlines and per-network admission limits are described in
[capacity and quotas](production.md#capacity-and-quotas).

Local HTTP endpoints have a deadline of `server.request_timeout` (default 30 seconds) and
return `408` on expiry. Proxy connection attempts share that budget, and uploads use it
too, with the same value as the downstream read timeout. Upstream reads and writes use `server.upstream.timeout.read`.
This is an inactivity limit, not a deadline for the complete response. Streaming
responses and upgraded WebSocket sessions can outlive these request budgets.

Startup validates policy difficulties, paths, timeouts, and queue and session
capacities. Every environment rejects placeholder or shorter-than-32-byte signing keys.
Production also rejects debug score headers. Stratum pool passwords are redacted in
configuration logs.

RandomX requires a click before solver initialization. The page discloses CPU and memory
use, and Stratum pool mode explicitly discloses submitted mining work. Workers are terminated
when the challenge completes, fails, or leaves the page. Browser API calls have a
30-second deadline, and failures show a retry button that reloads the original URL with
a fresh presentation token. Configure challenge and session lifetimes for the selected
difficulty and expected browser throughput. RandomX solve times depend on the device and
difficulty.

## Proof API rate limits

Rate limiting is enabled by default for the proof API, session requests, challenge
pages, exchange, refresh and WebSocket upgrades. Each request uses one client unit.
The global work bucket is charged after signed token validation for challenge issue,
proof verification, hook verification (including callbacks), and WebSocket job admission.
Eligible WebSocket share submissions also consume a global work unit. Session, page,
exchange and refresh requests use only the client bucket. Rejected requests return `429`, `Retry-After`, and
`Cache-Control: no-store`, with a JSON error body. A rejected refresh URL returns the refresh
page instead, and a rejected challenge page that accepts HTML returns the challenge page in its
`limited` state; both pages load the same URL again after the delay. Client configuration, operational endpoints, assets, and application proxy
traffic do not use this proof quota. All requests remain subject to connection and
request concurrency limits.

```yaml
pow:
  rate_limit:
    enabled: true
    client:
      burst: 10
      refill_per_second: 0.1
      ipv6_prefix: 64
    global:
      burst: 64
      refill_per_second: 16
    max_clients: 4096
```

These defaults permit a burst of 10 proof requests per client and replenish one request
every 10 seconds. The global bucket permits a burst of 64 and replenishes 16 requests
per second. Limits are local to each gateway instance. Multiple instances have separate
quotas. They do not replace the verifier's queue or Stratum pool connection limits.

Client identity is the resolved client address; see
[client address and forwarding](configuration.md#client-address-and-forwarding).
An IPv4 client gets the bucket of its full address, and IPv4-mapped IPv6 addresses share
that bucket. An IPv6 client gets the bucket of its network of `client.ipv6_prefix` bits.
One host usually holds a whole `/64`, so a quota per IPv6 address lets that host rotate
addresses and drain the global bucket. Clients behind an untrusted reverse proxy or NAT
share that peer's quota. Configure trusted proxies or enforce client quotas at the edge.
`Gateway::serve` gets peer addresses from accepted TCP sockets. Requests without connection
information share an anonymous bucket.

The client table is bounded by `max_clients`. At capacity, a fresh network evicts the
least recently used bucket, including a partly used bucket. A full table therefore
permits admission of fresh networks. Returning evicted networks receive a fresh client
burst; costly work still consumes the independent global quota. No background cleanup
task or external store is required. Set `enabled: false` to disable this limiter explicitly.

## Logging

`RUST_LOG` accepts a `tracing` filter and defaults to `rilgate=info,pingora=error`.

Generated request IDs are UUIDv7 with ordering within each worker. The
[request ID rule](configuration.md#client-address-and-forwarding) decides when an
incoming `x-request-id` is kept.

Per-request diagnostics (the HTTP completion event, presented challenges and missing
translations) are `DEBUG`, so the default does not emit them. Policy decisions use
`INFO` when [`server.decision_log`](configuration.md#policy-decision-logs) selects
them, and the default `off` selects none. If you enable them, they add log output for each request and can affect
throughput. Raise them for a specific subsystem:

```bash
RUST_LOG=rilgate_gateway::transport::server=debug   # HTTP completion events
RUST_LOG=rilgate_gateway::proxy::gate=debug          # gate diagnostics
```

Startup and successful reload events use `INFO`. At startup, the `Gateway settings`
event gives the rule count, the default action and algorithm, the enabled HashWX and
RandomX algorithms, the trusted proxy count, the client IP header, the decision log
level, the metrics state and the challenge and denial statuses. It contains no secrets.
Startup also logs the web snapshot with its template and locale counts, and
`Policy reloaded` gives the rule count of the new policy. An IP set or ASN set logs its
first load at `INFO`. A later refresh that changes its entry count logs at `DEBUG`, which
`rilgate_ip_feeds::refresh=debug` in `RUST_LOG` shows.

Shutdown events use `INFO`. The gateway logs the shutdown signal name, the open
connection count before the drain and `Rilgate stopped` at the end. A drain that
exceeds `server.shutdown_timeout` (default 30 seconds) logs `WARN` and closes the remaining connections.

A proxied request that fails with 502 or 504 because of an upstream error logs
`Upstream requests are failing` at `WARN`, at most once every 10 seconds, with the
failures since the last upstream response. The first upstream response after that
warning logs `Upstream requests succeed again` at `INFO` with the failure count. HTTP
completion events also include each upstream error.

A remote IP or ASN set logs `INFO` with its entry count at the first load and when the
count changes. A GeoIP database logs `INFO` when a new database loads.

A Stratum pool logs `INFO` at its first connection and at the first connection after a
failure. WebSocket Stratum pool session loss uses `WARN`.

HTTP job-fetch failures use rate-limited `WARN` events with cumulative counters.
Pooled connection details use `DEBUG`. HTTP completion events, including individual
5xx responses, use `DEBUG`. Internal application errors retain their explicit
`ERROR` logs. Failed web snapshot builds and reloads use `ERROR`.

See [production operations](production.md) for connection and request limits, readiness
behavior, Prometheus metrics and deployment trust boundaries.

## Open Graph passthrough

With `site.open_graph.enabled: true`, an unauthenticated protected GET that
receives an HTML challenge looks up anonymous upstream metadata. Allowed
requests, authenticated requests, HEAD, JSON challenges, the embedded challenge
page, denial pages and error pages do not look up tags. A nonempty
`site.open_graph.override` renders configured tags without an upstream fetch.
The optional `site.open_graph.when` condition selects which eligible requests
look up tags, including overrides. It uses the same host, request fields and
live IP sets as policy rules. Unknown conditions skip the lookup. Score matchers
are only available in policy rules.

Prefetches use the same upstream path mapping as application forwarding and
verify TLS against the upstream hostname. Each GET sends the configured
`request_headers` and an HTML Accept header. Client cookies, authorization and
other client headers stay out of the request. Host follows
`server.upstream.preserve_host`. Only status 200 with media type `text/html` or
`application/xhtml+xml` and no content encoding other than `identity` is parsed.
Redirects must preserve the original scheme, host and port; at most
`max_redirects` (default 3) redirects are followed.

The incremental parser reads only `<meta>` elements in the head and skips
comments and the content of `script`, `style`, `title`, `textarea`, `noscript`
and `template`. Reading stops at `</head>`, the first `<body>` element or
`max_page_size` (default 512 KiB). Tags already read at the size limit are kept. The configurable
`site.open_graph.tags` allowlist defaults to `og:`, `twitter:` and `fediverse:`
prefixes plus `description`, `keywords` and `author`. Names use ASCII lowercase
and must consist of `a-z`, `0-9`, `:`, `_`, `.` and `-`. Up to `max_tags` (default 32) tags are kept
in document order, including repeated names. Names longer than 64 bytes are
skipped; content drops control characters, turns tabs and line breaks into
spaces, and is truncated to 1024 bytes at a character boundary. Fetched tags
keep `property` when the element has that attribute, otherwise `name`. Override
tags use `property` when the tag name contains a colon and `name` otherwise.
Template autoescaping protects attribute values.

At most `max_concurrent_fetches` (default 16) fetches run concurrently, each bounded by
`fetch_timeout` (default 10 seconds). Concurrent
lookups of one key share a fetch. A full fetch limit returns without tags and
caches nothing. Connection errors, fetch deadlines, status, media type or encoding
rejections and redirect rejections use `negative_ttl`. Successful empty pages
use `ttl`. A response that reaches `site.open_graph.timeout` renders without
tags while the fetch continues for later requests. Lookup failures leave the
challenge response usable.

`rilgate_open_graph_lookups_total{result}` counts lookups with results `hit`,
`fetched`, `failed`, `timeout`, `busy` and `override`. `timeout` counts
responses that stop waiting before the fetch completes; `busy` counts lookups
skipped because all fetch slots are occupied. Requests that `when` does not
select are not counted.
