# Configuration

The YAML contract has eight groups: `environment`, `server`, `site`,
`security`, `pow`, `challenge_hooks`, `signals`, and `policy`. The `signals` group holds data sources
and the `policy` group holds rules; see [signals](signals.md).
Configuration has no schema version.
Unknown fields, unsupported values and conflicting settings are errors in every
environment. A renamed or removed key is also an error, and the error names the
replacement when one exists.

The minimal configuration requires an upstream URL. Production deployments also set a
signing secret:

```yaml
server:
  upstream:
    url: http://127.0.0.1:3000
security:
  secret: "${RILGATE_SECURITY_SECRET}"
```

1. Generate at least 256 bits of randomness with `openssl rand -hex 32`.
2. Supply `RILGATE_SECURITY_SECRET` through the process environment or deployment secret store.

Without `security.secret` and `security.keys`, the gateway generates a random 32-byte
secret at each start and reports the `generated-secret` warning. Access cookies and
proofs signed with it end at restart, and other instances cannot verify them. Use a
configured secret for production and for more than one instance. `config check --strict`
rejects a configuration without a secret.

Rilgate derives independent challenge and authentication keys using HKDF-SHA256 with
separate context identifiers. Secret length is checked. Inspection of a string cannot
establish randomness. Never commit a real secret.

The defaults are production mode, an IPv4 wildcard listener at `:8080`, embedded
site resources, local Fast verification, and the balanced policy. RandomX and pool access are
opt-in. The balanced preset challenges application traffic at Fast difficulty 2
regardless of User-Agent, with public exceptions described in [policies](policy.md).
HTTPS is required for production authentication cookies.

The [default configuration](../config/rilgate.yml) includes the setting reference
in comments. [Feature examples](../config/examples/) live under
`config/examples/`: [custom policy](../config/examples/custom.yml),
[HashWX](../config/examples/hashwx.yml), [RandomX](../config/examples/randomx.yml)
and [multiple files](../config/examples/includes.yml). The source catalogs in
`config/rules/`, `config/policies/`, `config/signals/` and `config/hooks/` are embedded into the binary; see
[built-in policies and rules](policy.md#built-in-policies-and-rules).

## Loading and validation

Rilgate reads `--config FILE`, then `RILGATE_CONFIG`. Without either, it reads the first of
`rilgate.yml` and `config/rilgate.yml` in the working directory that exists, and warns when both
exist. An explicitly selected missing file fails.

If no default file exists, `RILGATE_SERVER_UPSTREAM_URL` and `RILGATE_SECURITY_SECRET` can supply the essentials.
Rilgate loads `.env` from the working directory, or loads the file named by
`--env-file`. Existing process variables remain unchanged.

YAML is parsed before string interpolation, so environment values cannot inject YAML
structure. References are converted according to the expected scalar type. Strings
remain strings.

Booleans need `true` or `false`. Numbers must fit their numeric type. Literal
YAML values retain strict typing. `${VARIABLE_NAME}` requires a present, nonempty UTF-8
variable. Shell substitution and default-value syntax are unsupported.

Each scalar setting and each list of scalars has a flag and an environment variable. Maps and
lists of maps use YAML and scalar interpolation: policy rules, score thresholds, IP and ASN sets,
counters, [challenge hooks](#challenge-hooks), previous signing keys, extra Content Security Policy
sources, and the Open Graph `when`, `request_headers` and `override` settings. Precedence is
flag, then variable, then YAML, then the default. The flag is the YAML path with
`.` and `_` replaced by `-`. The variable is `RILGATE_`
followed by the flag in upper snake case. Indexed pool and proxy entries use variables without flags.
[`.env.example`](../.env.example) lists every variable with its default.

| YAML path | Flag | Variable |
| --- | --- | --- |
| `environment` | `--environment`, `-E` | `RILGATE_ENVIRONMENT` |
| `server.upstream.url` | `--server-upstream-url`, `-u` | `RILGATE_SERVER_UPSTREAM_URL` |
| `server.listen` | `--server-listen`, `-l` | `RILGATE_SERVER_LISTEN` |
| `server.operations.listen` | `--server-operations-listen` | `RILGATE_SERVER_OPERATIONS_LISTEN` |
| `server.operations.base_path` | `--server-operations-base-path` | `RILGATE_SERVER_OPERATIONS_BASE_PATH` |
| `server.operations.reload` | `--server-operations-reload` | `RILGATE_SERVER_OPERATIONS_RELOAD` |
| `server.watch_config` | `--server-watch-config` | `RILGATE_SERVER_WATCH_CONFIG` |
| `security.secret` | `--security-secret`, `-s` | `RILGATE_SECURITY_SECRET` |
| `server.max_connections` | `--server-max-connections` | `RILGATE_SERVER_MAX_CONNECTIONS` |
| `site.i18n.default` | `--site-i18n-default` | `RILGATE_SITE_I18N_DEFAULT` |
| `signals.dns.timeout` | `--signals-dns-timeout` | `RILGATE_SIGNALS_DNS_TIMEOUT` |
| `policy.default_action` | `--policy-default-action` | `RILGATE_POLICY_DEFAULT_ACTION` |
| `pow.stratum_pool.pools[0].address` | none | `RILGATE_POW_STRATUM_POOL_POOLS_0_ADDRESS` |

`rilgate --help` lists shared scalar settings with their YAML paths and defaults. Values are validated by
the schema exactly like `${VARIABLE_NAME}` references, so durations take `5s` and
sizes take `16MiB`. An invalid value names its flag or variable.

Boolean flags alone mean `true` and accept `--flag=false`. Lists are comma-separated
or repeated and replace the YAML list. An empty value clears it.

A value below an optional section enables that section with defaults for the rest. For example,
any `pow.stratum_pool.*` value enables pool access, and `security.keys.challenge` with
`security.keys.auth` selects explicit keys. Pass each secret through its variable, such as
`RILGATE_SECURITY_SECRET`. Do not use a secret flag such as `--security-secret`, because process
arguments are visible to other local users.

`server.listen` takes one address or a list of up to 16, such as `[":8080", "[::]:8443"]`. `--server-listen`
and `RILGATE_SERVER_LISTEN` take a comma-separated list. `[::]:8080` accepts IPv4 and IPv6 on
every operating system. When the list also holds `:8080` or `0.0.0.0:8080` with the
same port, the IPv4 wildcard serves IPv4 and `[::]:8080` serves IPv6 only. Other IPv6
addresses are IPv6 only. Duplicate addresses are rejected.

`server.operations.listen` uses the same address syntax and accepts one address or a list of up to 16.
It defaults to `[]` (disabled). Its flag and environment variable take a
comma-separated list. Duplicate addresses and addresses equal to any `server.listen`
address are rejected. Dual-stack binding considers both lists together.

Only the operations listeners serve the operational routes `/live`, `/health`, `/ready`
and `/metrics`, below `server.operations.base_path`. The default base path `/api` gives
`/api/live`, `/api/health`, `/api/ready` and `/api/metrics`. The base path starts with `/` and has
no trailing slash. An empty base path serves the routes from the root, such as `/live`.
`site.base_path` does not apply to these routes. Enable `server.operations.reload` to also
serve `POST {server.operations.base_path}/reload`. Operations listeners return 404 for all
other paths and never evaluate policy or proxy upstream.

```yaml
server:
  operations:
    listen: 127.0.0.1:9090
    base_path: /api
    metrics: true
    readiness_timeout: 2s
```

These endpoints have no authentication. Bind them to loopback or a private monitoring
network. `server.operations.metrics` enables `/metrics`; when it is `false`, that route returns 404.
`server.operations.readiness_timeout` limits each dependency probe of `/ready`, at most `30s`.
With the default empty list, these routes are served nowhere.

`--port` (`RILGATE_PORT`) replaces the port of every `server.listen` address. It
preserves operations addresses. `--log-level` (`RUST_LOG`) sets the log filter and
`--log-format` (`RILGATE_LOG_FORMAT`) selects `text` or `json` output. Old automatic
`POW_*`, `WEB_*`, `SERVE_*`, `ENV`, `PORT`, and
`CONFIG` aliases are unsupported.

`rilgate upgrade` replaces the running binary with the latest GitHub release, or the tag
given by `--version`, after it verifies the release signature of `SHA256SUMS` and the
checksum of the binary. A static Linux binary
upgrades to the static build of the release. It keeps the current
binary when the release is not newer unless `--force` is set.

Run these from the directory that holds `rilgate.yml`, or add `--config FILE` for a file
elsewhere:

```bash
rilgate config check
rilgate config show
rilgate config show --defaults
rilgate reload
```

`check` validates fields, cross-field constraints, policy expressions, and
algorithm selection. It does not open a listener or contact dependencies. `show`
produces resolved YAML with every signing key, pool password and hook secret redacted.

By default it omits unchanged defaults. `--defaults` includes the whole schema. A
redacted result is for inspection and cannot be used as a secret-bearing configuration.
Validate external templates with `rilgate web validate DIRECTORY`.

## Splitting configuration files

Use `!include` at any value position to load a local YAML file. See the
[multi-file example](../config/examples/includes.yml) for sections,
nested includes, CIDR lists and policy rules.

```yaml
# rilgate.yml
server: !include ./config/server.yml
security: !include ./config/security.yml
policy:
  default_action: challenge
  rules:
    - name: health
      when: {path: {exact: /health}}
      action: allow
    - !include ./config/bot-rules.yml
```

```yaml
# config/server.yml
upstream:
  url: http://127.0.0.1:3000
```

```yaml
# config/security.yml
secret: "${RILGATE_SECURITY_SECRET}"
```

```yaml
# config/bot-rules.yml
- name: badbot
  when: {user_agent: {contains: BadBot}}
  action: deny
- name: scraper
  when: {user_agent: {contains: ExampleScraper}}
  action: deny
```

Use `builtin:` to load resources shipped inside the binary:

```yaml
policy: !include builtin:policies/balanced.yml
```

Or insert a built-in rule in a custom policy:

```yaml
policy:
  rules:
    - !include builtin:rules/public-endpoints.yml
    - !include ./local-rules.yml
    - !include builtin:rules/challenge-all.yml
```

The built-in catalogs are `rules/`, `policies/`, `signals/` and `hooks/`. Example configurations are
local files. A built-in reference always selects embedded content, with no
filesystem fallback or shadowing. Relative includes inside a built-in document
stay inside the catalogs; `../rules/...` resolves from a built-in policy to a
built-in rule. Built-in paths use forward slashes and cannot escape the catalog
root. Built-in references also work in the string-based configuration parser;
local includes require a source file context.

A file supplies the value at the include position, without repeating the parent
key. Mapping values can mix inline content and includes. Includes can also
supply scalars, an entire list, or the root document.

When a direct list item is `!include`, a list from that file inserts its items
into the containing list in declaration order. A map or scalar inserts one
item. Ordinary nested lists preserve their structure. Use `<<` to merge maps
into their parent. The resolved values must satisfy the existing schema.

Relative include paths resolve from the directory of the file containing the
tag, independent of the process working directory. Absolute paths are also
accepted. Include paths are literal strings; `${ENV}` references are supported
in configuration values inside the files. Other path settings retain their
existing path rules. YAML anchors and aliases stay within their own document.

Includes resolve before environment interpolation and environment/CLI overrides.
Precedence remains flags, variables, resolved YAML, then defaults. `config check`
and verifier commands use the same loader. `config show` emits resolved YAML,
keeps secret redaction and omits unchanged defaults unless `--defaults` is set.
Verifier output retains its existing subset of settings.

Each included file must contain one nonempty YAML document. Explicit `null` and
empty lists are values subject to schema validation. Missing files, invalid
YAML, unsupported tags, cycles and exceeded limits stop loading. Errors report
file and include context, with parser line/column when available. Schema errors
after parsing identify logical configuration paths; semantic errors involving
several fields can report several sources.

Loading is bounded to 1 MiB of input across all sources, 256 source reads, 16 active
sources in an include chain including the main document, 64 levels of traversal and
65,536 visited value nodes including include nodes. Repeated includes count
again toward the budgets. Embedded content counts toward these same budgets.
Parser recursion and alias-repetition limits also
apply. Files must contain UTF-8 YAML. URL loading and glob patterns are unsupported.

### Reloading the policy

Use one of these triggers to reload the signals and policy sections:

- On Unix, send `SIGHUP` to the gateway process.
- Enable `server.operations.reload` and run `rilgate reload`, or send a request to the reload route.
- Enable `server.watch_config` to watch the main file and all file-based `!include` sources.

Both settings default to `false`. Use `--server-operations-reload` or
`RILGATE_SERVER_OPERATIONS_RELOAD` for the route, and `--server-watch-config` or
`RILGATE_SERVER_WATCH_CONFIG` for the watcher. Changes to either setting require a restart.
The watcher ignores access events and reloads after 500 ms without a file change.
It tracks added and removed includes after a successful load. `builtin:` sources are embedded and have no file to watch.
With configuration from flags and environment only, Rilgate logs a warning and starts no configuration watcher.
An invalid file keeps the running policy. The next valid save can apply.

```yaml
server:
  operations:
    listen: 127.0.0.1:9090
    reload: true
  watch_config: true
```

```sh
rilgate --config rilgate.yml reload
docker-compose exec rilgate rilgate reload
```

The command uses the same file lookup, environment and flags as `serve`.
It uses the first operations address, replaces wildcard IP addresses with loopback,
and sends plain HTTP/1.1 with a 10 s timeout. It sends no credentials and follows no redirects.
The reload route needs an operations listener. Keep that listener private.
A connection failure or 404 reports that the gateway may be stopped or `server.operations.reload` may be off.

The route is `POST {server.operations.base_path}/reload` on the operations listener only.
It is absent when `server.operations.reload` is `false` (404).
Any request with an `Origin` header receives 403. Other methods receive 405 with `Allow: POST`.
The request body is ignored. The server reads its own configuration with its own environment,
working directory and saved overrides. Reload requests run one at a time.

| HTTP status | JSON response |
| --- | --- |
| 200 | `{"status":"reloaded"}` or `{"status":"unchanged"}` |
| 409 | `{"status":"restart_required","sections":["server","site"]}` (changed section names) |
| 500 | `{"status":"failed","error":"<error chain>"}` |

Responses use `application/json`. The command prints `Policy reloaded` or `Policy is unchanged`
and exits 0. A restart reports `Configuration change needs a restart: server, site` and exits 1.
Other errors print `Reload failed: <error>` and exit 1. Rejected changes keep the running configuration.

Docker Desktop file events from a macOS or Windows host often do not reach the container.
Use `docker-compose exec rilgate rilgate reload` in that case.

The reload applies the `policy` section: rules, IP sets, GeoIP databases, DNS settings, the
honeypot and the `site.open_graph.when` condition that uses the new IP sets and
databases. Requests that are in progress finish with the policy they started with.

The reload applies nothing in these cases, and the running configuration stays:

- Another section differs from the running one. Rilgate logs the names of those
  sections with "Configuration change needs a restart".
- The new configuration fails to load or validate, or the new policy fails to
  compile. A policy that removes an IP set or database that the Open Graph
  condition uses fails in the same way. Rilgate logs the error.

A remote IP set or GeoIP database whose source is unchanged keeps its loaded data
across a reload, so verified crawlers stay known and MaxMind downloads do not repeat.
Its next fetch follows its last success and its `refresh` value. A new set or database,
or one with a changed source, loads from the start.

To split an existing configuration, move a section's value into a separate
file, replace the value with `!include ./path.yml`, and run:

```sh
rilgate --config rilgate.yml config check
rilgate --config rilgate.yml config show
```

### Merging and overriding

Use `<<` in any mapping, including the document root, to merge a map or a list
of maps. Bases apply in list order, with later bases taking precedence. Inline
sibling keys take precedence over every base, regardless of where `<<` appears.
Maps merge recursively; lists and scalars replace the previous value whole.
Explicit `null` also replaces the previous value, subject to schema validation.

```yaml
signals:
  ip_sets:
    <<: !include builtin:signals/crawler-ip-sets.yml
    internal: {cidrs: [10.0.0.0/8]}
policy:
  <<: !include builtin:policies/crawler-protection.yml
  default_action: challenge
```

For several bases, use `<<: [!include ./base-policy.yml, !include ./site-policy.yml]`.
Inline maps and YAML aliases within the same document also work as bases. A direct
include in the base list inserts its items if it supplies a list of maps. Nested
includes and merges resolve before their base is merged. Other base types fail
with source context. Keys keep their first position across bases, followed by new
inline keys. Errors retain the source and file-local path of the winning value.
`config show` contains the resolved values, with no `<<` or `!include`.

## Environment checks

Validation also checks settings against the selected `environment`. An error stops
`config check` and startup. Commands print a warning on standard error, and `serve`
logs it.

Startup continues because the setting is valid in some deployments. Each finding ends
with a stable identifier. `rilgate config check --strict` fails when any warning is present. To enforce a
warning-free configuration, run it in CI or before deployment.

| Identifier | Environment | Level | Condition |
| --- | --- | --- | --- |
| `verifier-remote-plain-http` | production | error | A selected remote endpoint uses HTTP |
| `verifier-remote-credentials` | production | error | Remote hashing lacks CA, client certificate or client key |
| `verifier-remote-missing` | both | error | Order selects remote without an endpoint |
| `verifier-local-fallback` | both | warning | Local follows remote; outages can build a 256 MiB cache on every gateway |
| `verifier-remote-unused` | both | warning | Order selects remote while no challenge selects RandomX |
| `stratum-pool-plain-tcp` | both | production error, development warning | A public pool has TLS disabled |
| `stratum-proxy-plain-credentials` | both | production error, development warning | A public proxy has credentials |
| `stratum-pool-per-challenge-public` | both | warning | A public pool uses per-challenge job sessions |
| `trusted-proxy-broad` | production | error | A public `server.trusted_proxies` network is broader than `/8` (IPv4) or `/16` (IPv6) |
| `debug-score-header` | production | error | `policy.score.debug_header.enabled` is `true` |
| `ip-set-plain-http` | production | error | A remote IP set `url` does not use `https` |
| `asn-set-plain-http` | production | error | A remote ASN set `url` does not use `https` |
| `trusted-proxy-public` | production | warning | A `server.trusted_proxies` network contains public addresses, such as CDN ranges |
| `operations-listen-public` | production | warning | A `server.operations.listen` address is outside loopback and private networks, including `0.0.0.0` |
| `proof-rate-limit-disabled` | production | warning | `pow.rate_limit.enabled` is `false` |
| `resource-watch-enabled` | production | warning | `site.resources.watch.enabled` is `true` |
| `auth-ttl-long` | production | warning | `security.auth.ttl` exceeds `7d` |
| `development-public-listener` | development | warning | A `server.listen` address is beyond loopback, including the default `:8080` |
| `metrics-unreachable` | both | warning | `server.operations.metrics` is `true` with no `server.operations.listen` address |
| `response-status-without-page` | both | warning | `site.responses.challenge_status` or `deny_status` is 1xx, 204, 205 or 304, so the page does not reach the client |
| `generated-secret` | both | warning | Neither `security.secret` nor `security.keys` is set, so the gateway signs with a random secret for each start |

Loopback, private (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fc00::/7`), shared
(`100.64.0.0/10`) and link-local networks count as non-public. Signing key strength is
checked in every environment.

For pool and proxy checks, single-label DNS names, such as `p2pool`, count as
non-public. Names under `.local`, `.internal`, `.lan`, `.home.arpa`, `.svc` and
`.cluster.local` also count as non-public. These checks ignore letter case and a
final dot in a DNS name.

## Defaults

Durations use units such as `300ms`, `5s`, `1m`, `6h`.
Timeouts retain subsecond precision. Token TTLs need positive whole seconds because
signed claims use Unix seconds. Durations are positive and at most one year. Readiness
is at most 30s, and resource-watch debounce is at most 60s. Sizes need a positive
integer with `B`, `KiB`, `MiB`, or `GiB`, without rounding
or overflow.

| Setting | Default |
| --- | --- |
| `environment` | `production` |
| `server.listen` | `:8080` (one address or a list) |
| `server.operations.listen` | `[]` (disabled) |
| `server.operations.base_path` | `/api` |
| `server.operations.reload`, `.metrics`, `.readiness_timeout` | `false`, `false`, `2s` |
| `server.watch_config` | `false` |
| `server.upstream.preserve_host` | `true` |
| `server.upstream.max_body_size` | `16MiB` |
| `server.upstream.client_ip_headers` | `[x-forwarded-for, x-real-ip, forwarded]`, replaced with the resolved client address; `[]` forwards them unchanged |
| `server.upstream.strip_headers` | `[]`, extra headers removed from untrusted peers (at most 64 HTTP header names) |
| `server.upstream.timeout.connect`, `.read`, `.idle` | `5s`, `30s`, `90s` |
| `server.upstream.dns_ttl` | `1m` (1s to 1h) |
| `server.max_connections`, `.max_requests`, `.h2_max_streams` | `1024`, `512`, `64` |
| `server.max_connections_per_client` | `64`, range `1..1000000`, open connections per client network |
| `server.header_timeout`, `.idle_timeout` | `10s`, `60s`, each from `1ms` to `10m` |
| `server.trusted_proxies` | `[]`, trust no peers |
| `server.client_ip_header` | none, use `X-Forwarded-For` from trusted peers |
| `server.decision_log` | `off`, log no policy decisions |
| `server.request_timeout` | `30s` |
| `server.websocket_write_timeout` | `5s` (100ms to 1m) |
| `server.shutdown_timeout` | `30s` (1s to 10m) |
| `server.backlog` | `1024` (1 to 65535) |
| `site.name`, `.url`, `.brand_id`, `.base_path`, `.stylesheet` | `Rilgate`, `https://rilgate.com`, `rilgate`, `/.well-known/<brand_id>`, `css/rilgate.css` |
| `site.logo.image`, `.dark_image`, `.alt` | none, none, `site.name` |
| `site.resources.directory`, `.seed` | none, `if_empty` |
| `site.resources.watch.enabled`, `.debounce` | `false`, `300ms` |
| `site.templates.cache`, `.strict`, `.recursion_limit`, `.fuel` | `true`, `true`, `64`, `50000` |
| `site.i18n.default`, `.supported`, `.strict`, `.cookie` | `en`, `[]` (discover), `false`, `<brand_id>_lang` |
| `security.auth.cookie`, `.ttl`, `.domains` | `<brand_id>_auth`, `6h`, `[]` |
| `pow.default_algorithm` | `fast` |
| `pow.challenge.ttl`, `.receipt_ttl` | `1m`, `30s` |
| `pow.rate_limit.enabled`, `.max_clients` | `true`, `4096` |
| `pow.rate_limit.client.burst`, `.refill_per_second`, `.ipv6_prefix` | `10`, `0.1`, `64` |
| `pow.rate_limit.global.burst`, `.refill_per_second` | `64`, `16` |
| `pow.algorithms.randomx.challenge_ttl`, `.nonce_offset`, `.verifier_queue` | `1h`, `39`, `8` |
| `pow.algorithms.randomx.cache.idle_timeout` | `30m` (0s disables release, at most 7d) |
| `pow.algorithms.randomx.verify.mode` | `gateway` (`gateway` or `pool_share`; see [verification modes](pow.md#verification-modes)) |
| `pow.algorithms.randomx.verify.order` | `[local]` (1-2 distinct entries: local, remote) |
| `pow.algorithms.randomx.verify.remote.endpoint` | none (required for remote; HTTPS origin, HTTP only in development) |
| `pow.algorithms.randomx.verify.remote.server_name` | endpoint host |
| `pow.algorithms.randomx.verify.remote.on_deadline_rejected` | `fallback` (`fallback` tries the next hasher; `reject` returns 401) |
| `pow.algorithms.randomx.verify.remote.timeout` | `2s` (100ms to 30s, also bounded by challenge expiry) |
| `pow.algorithms.randomx.verify.remote.tls.ca`, `.client_cert`, `.client_key` | none (all required in production; client cert and key must be paired; absent CA uses webpki roots in development) |
| `pow.algorithms.randomx.difficulty.base`, `.score_step`, `.max` | `1000`, `10`, `32000` |
| `pow.algorithms.randomx.browser.module` | `/static/js/solvers/randomx/solver.js` |
| `signals.feeds.timeout`, `.first_load_retry`, `.retry` | `30s` (1s to 10m), `15s` (1s to `retry`), `5m` (1m to 1d) |
| `signals.host_load.interval` | `5s` (1s to 1m) |
| `signals.ip_sets.<name>.refresh`, `.max_stale` | `24h` (1m to 30d), `7d` (refresh to 30d) |
| `signals.asn_sets.<name>.refresh`, `.max_stale` | `24h` (1m to 30d), `7d` (refresh to 30d) |

When `pow.stratum_pool` is enabled, its defaults are:

- One pool named `default`, at `127.0.0.1:3333`, with login `x+{difficulty}` and password `x`.
- No proxies, TLS disabled, failover timeout `15s`, failover cooldown `30s`, `2` job attempts, and agent `rilgate/<version>`.
- Connect timeout `5s`, submit timeout `20s` and keepalive interval `1m`.
- Session capacity `64` and session TTL `15m`; browser admission and share limits
  follow [pool session configuration](#stratum-pools-and-proxies).
- Job-session mode `pooled`, maximum `16`, and idle `1m`.

Set mode `per_challenge` to create one connection per job. `max` and `idle`
configure the pooled mode. Zero never selects a job acquisition strategy.

An explicit policy defaults to `default_action: allow`, no rules, score initial
`0`, debug header disabled with name `x-pow-weight`, and no thresholds. Custom
settings can be supplied directly or merged with preset files. Signals default to no IP sets. An IP set feed `url` must use `https`
in production. Development also accepts `http`. Debug headers are forbidden in
production.

## Server

### Client address and forwarding

Rilgate resolves one client address for each request. Policy conditions, IP sets,
authentication bindings, proof API quotas and decision logs all use that address.

The address is the socket peer, with an IPv4-mapped IPv6 address resolved to IPv4.
`server.trusted_proxies` lists the immediate proxy peers allowed to supply another address.
The default list is empty. Never trust an entire public network; the
`trusted-proxy-broad` and `trusted-proxy-public` [environment checks](#environment-checks)
report broad and public networks. Headers from any other peer are ignored.

When the socket peer is a trusted proxy, Rilgate reads the address from the first source
that is present:

1. The header named by `server.client_ip_header`, such as `cf-connecting-ip`. The header
   holds one IP address. Duplicate values, address lists and invalid IP addresses are
   rejected. Use `RILGATE_SERVER_CLIENT_IP_HEADER` or `--server-client-ip-header` to set
   the header through the environment or CLI.
2. The `X-Forwarded-For` header, read from right to left until the nearest untrusted hop.
   A malformed chain is rejected. This source also applies when
   `server.client_ip_header` is unset.

The edge must overwrite these headers. `Forwarded` is not used to resolve the address.

Before a request reaches the upstream, Rilgate removes `x-original-url`, `x-rewrite-url`,
`x-forwarded-host`, `x-forwarded-proto`, `x-forwarded-port`, `true-client-ip`,
`cf-connecting-ip`, `x-client-ip` and `x-cluster-client-ip` from untrusted socket peers.
`server.upstream.strip_headers` adds up to 64 header names to that removal set. It defaults
to `[]` and accepts `--server-upstream-strip-headers` and
`RILGATE_SERVER_UPSTREAM_STRIP_HEADERS` as comma-separated lists. Values from trusted
proxies pass through. Rilgate sets `X-Forwarded-Host` and `X-Forwarded-Proto` from the
received request host and transport scheme when a trusted proxy did not send them, and
always for untrusted peers. An edge that terminates TLS must be listed in
`server.trusted_proxies`, or the upstream receives `X-Forwarded-Proto: http`.

Rilgate removes every value of the headers in
`server.upstream.client_ip_headers` and writes the resolved client address in each one.
The default list is `x-forwarded-for`, `x-real-ip` and `forwarded`. `Forwarded` receives
`for=<address>`, with an IPv6 address as `for="[<address>]"`. The other headers receive the
bare address. A request without a resolved address receives none of them. An empty list
leaves these headers as the client or edge sent them. The cookie named by
`security.auth.cookie` is removed from the `Cookie` header, and other cookies stay
unchanged. The same rules apply to WebSocket upgrades. An upstream that trusts forwarded
headers therefore sees the client that the policy used.

Generated request IDs are UUIDv7. Rilgate keeps an incoming `x-request-id` only from a
trusted proxy, and only when the value has 1 to 128 ASCII letters, digits, `.`, `_` or
`-`. Other requests receive a generated ID.

The `edge_headers` policy condition reads headers that the edge sets, such as a TLS
fingerprint. It matches only when the socket peer is a trusted proxy; from any other peer
the headers count as absent. See [conditions](policy.md#conditions).

### Policy decision logs

`server.decision_log` controls policy decision logs at info level. The default `off`
logs no decisions, so the info log shows lifecycle events, such as startup and
reload, and no line for each request. Set it to `deny` to log denied requests,
`challenge` to log denied and challenged requests, or `all` to include allowed
requests. Requests allowed by a valid authentication cookie are logged as `allow`.
The equivalent overrides are `RILGATE_SERVER_DECISION_LOG` and
`--server-decision-log`.

Each decision includes `request_id`, `client_ip`, `method`, `host`, `path`, `action`,
`rule`, `weight`, `algorithm`, `difficulty`, `hook`, `step`, `steps`, `unresolved`, and `fallback`.
These logs contain client IP addresses and request paths. Algorithm and difficulty describe
the presented PoW step, or the first required PoW step when none is presented. A hook step
has `hook` with its name and omits algorithm and difficulty. `step` is the 1-based
presented step, and `steps` lists the required summaries, such as `fast:2,hashwx:20`.
Step fields are absent for non-challenge decisions.

## Site

`site.name` is the display name on challenge pages, and `site.url` is the public
site URL. `site.brand_id` identifies client-visible names and defaults to `rilgate`.
It accepts 1 to 32 lowercase ASCII letters, digits or hyphens, starts with a letter,
and cannot end with a hyphen. It names the `<brand_id>-challenge` and
`<brand_id>-challenge-url` headers, the `<brand_id>:state` and `<brand_id>:verified` page messages, browser
storage keys and DOM attributes. When unset, `site.base_path` resolves to
`/.well-known/<brand_id>`, `security.auth.cookie` to `<brand_id>_auth`, and
`site.i18n.cookie` to `<brand_id>_lang`. Explicit values for these three settings
take precedence. `site.stylesheet` defaults to `css/rilgate.css`. Set it to rename
the stylesheet.

`site.logo` puts a logo above the heading of the challenge, refresh, denied and error
pages. Without it, the pages show text only:

```yaml
site:
  name: Example
  logo:
    image: img/logo.svg
    dark_image: img/logo-dark.svg
  resources:
    directory: /etc/rilgate/web
```

- `image` is a path under `static/` of `site.resources.directory`, or an absolute HTTP or
  HTTPS URL. The example reads `/etc/rilgate/web/static/img/logo.svg`.
- `dark_image` is optional. It replaces the logo when the browser uses a dark color scheme.
- `alt` is the text alternative for screen readers. It defaults to `site.name`. Set it when
  the logo names your website and the footer keeps "Protected by Rilgate".
- The logo is at most 220 pixels wide and 56 pixels high.
- The Content Security Policy permits the origin of an external logo automatically. The
  address must load without a challenge, or the page shows no logo.
- If a file is missing, `rilgate` reports it and uses the embedded pages without the logo.

### API response presentation

`site.responses.format` selects `auto`, `html` or `json`. Automatic mode
negotiates request headers. `site.responses.json_paths` can force JSON for API path prefixes. Operator
JSON templates under the external web resource directory can match an
application-specific envelope. See [AJAX and API integration](api-integration.md) for
notification headers, JSON body templates and iframe completion.

`site.responses.challenge_status` sets the HTML challenge status (default 200).
`site.responses.deny_status` sets the HTML denial status (default 200).
Both accept any HTTP status from 100 to 599. JSON challenges and JSON denials always
return 403. Every challenge response carries `<brand_id>-challenge: required`.
See [response status codes](web.md#response-status-codes) for status selection.

### Open Graph passthrough

`site.open_graph` exposes anonymous upstream preview metadata in HTML challenges for
protected GET requests. It is disabled by default:

```yaml
site:
  open_graph:
    enabled: false
    ttl: 24h
    negative_ttl: 5m
    timeout: 2s
    max_entries: 10000
    include_query: false
    request_headers:
      user-agent: Rilgate-OpenGraph/1.0
      x-forwarded-host: "{host}"
      x-forwarded-proto: https
    tags:
      prefixes: ["og:", "twitter:", "fediverse:"]
      names: [description, keywords, author]
    override: {}
```

`ttl` accepts `1m` through `7d` and also applies to successful pages with no tags.
`negative_ttl` accepts `10s` through `ttl` for failed lookups. `timeout` accepts
`100ms` through `10s` and limits how long the challenge response waits; the fetch
continues and fills the cache after that deadline. `max_entries` accepts 1 through
1,000,000. The cache is in memory per process. Its key contains the request host
and upstream path. `include_query: true` also includes the query in the key and
prefetch URL; the default shares one lookup across query variants.

`fetch_timeout` (default `10s`) limits the fetch in the background and accepts `timeout`
through `1m`. `max_concurrent_fetches` (`16`, 1 to 256) limits the load on the upstream; a
page over the limit has no preview tags. `max_page_size` (`512KiB`, `1KiB` to `4MiB`) is how
much of a page is read. `max_redirects` (`3`, 0 to 10) counts redirects on the same origin,
and `max_tags` (`32`, 1 to 128) limits the tags of one page.

`request_headers` replaces the default map, including when it is empty. Client
headers are never copied. Names are case-insensitive and stored lowercase; at
most 16 headers are accepted. Values support only `{host}`, expanded to the same
request host used for challenge binding. Unknown placeholders and invalid HTTP
header values are errors. Values have a 1024-byte limit; an expansion that exceeds
it or produces an invalid value skips that header. The names `host`,
`content-length`, `transfer-encoding`, `connection`, `upgrade`, `te`, `trailer`,
`keep-alive` and `proxy-connection` are forbidden. Host follows
`server.upstream.preserve_host`. Prefetches request HTML through the Accept header.

A nonempty `override` map renders configured tags without fetching. It accepts
at most 32 entries with names of at most 64 bytes and content of at most 1024
bytes. Each name must match `tags`, compared in ASCII lowercase.
`enabled: false` disables both fetching and preview rendering.

`tags.prefixes` matches the beginning of a tag name; `tags.names` matches a
whole name. Each configured list replaces its default independently; omitting a
list keeps its default. Entries are stored lowercase and must contain 1 to 64
bytes of `a-z`, `0-9`, `:`, `_`, `.` or `-`. Duplicate entries are errors. The
limits are 16 prefixes and 32 names; both lists cannot be empty.

`when` optionally selects requests with the shared [policy condition grammar](policy.md#conditions),
including `host` and `signals.ip_sets`. Without `when`, all eligible requests
look up tags. The selection also applies to overrides. A condition that evaluates
to unknown, such as an unloaded IP set, skips the lookup. Unselected requests do
not increment lookup metrics. `score` is rejected anywhere in `when` with its
configuration path because score is only available in policy rules.

For example, select two hosts and exclude an administrative path:

```yaml
site:
  open_graph:
    enabled: true
    when:
      all:
        - host: {in: [example.com, www.example.com]}
        - not: {path: {prefix: /admin/}}
```

See [gateway behavior](gateway.md#open-graph-passthrough) for fetch limits and
[web resources](web.md) for custom layout integration.

## Security

### Separate keys and rotation

`security.keys` sets separate challenge and authentication signing keys with rotation.
Use explicit keys when you need independent key management or rolling rotation. Do not
set a master secret in this mode. The two modes are mutually exclusive.

```yaml
security:
  keys:
    challenge: "${RILGATE_SECURITY_KEYS_CHALLENGE}"
    auth: "${RILGATE_SECURITY_KEYS_AUTH}"
    challenge_rotation:
      active_id: proof-next
      previous:
        proof-current: "${RILGATE_SECURITY_KEYS_CHALLENGE_PREVIOUS}"
    auth_rotation:
      active_id: auth-next
      previous:
        auth-current: "${RILGATE_SECURITY_KEYS_AUTH_PREVIOUS}"
```

Each key must have at least 32 bytes. Key IDs contain 1 to 32 ASCII letters, digits,
underscores or hyphens. Each ring permits at most eight verification keys.

The active ID cannot be in `previous`. Omit the active ID for unversioned signing. A
verification entry named `legacy` explicitly accepts unversioned signatures during a
named-key transition.

A change to a master secret invalidates its existing tokens. Explicit keys provide an
overlap window. Secrets never appear in configuration output or debug
representations. See [production rotation](production.md).

### Shared authentication cookie

An authentication cookie is valid for the host that issued it. When one gateway serves
several hosts of a domain, `security.auth.domains` lets them share the cookie. A visitor
who goes from `drive.example.com` to `docs.example.com` then solves one challenge.

```yaml
security:
  auth:
    domains: [example.com]
```

- An entry covers the domain and every host below it. If entries overlap, the most
  specific one applies. A host outside the list keeps a cookie of its own.
- One gateway can serve several domains, for example `[example.com, example.org]`. Each
  entry has its own cookie: a visitor of both domains solves one challenge for each.
- The policy still runs for each request. A host or a client that needs a stronger
  challenge gets it, also with a shared cookie.
- The browser sends the cookie to every host of the domain, also to those that this
  gateway does not serve. Name only domains whose hosts you all control.
- Do not use a public suffix such as `co.uk` or `github.io`. Browsers refuse a cookie for
  it, and each visitor gets the challenge again and again.
- When you add or remove an entry, the visitors of its hosts solve one new challenge. With
  several gateway instances, change all of them together: an instance with other domains
  challenges again.

### Authentication cookie binding

`security.auth.bind` ties the authentication cookie to the client that solved the
challenge. Without a binding the cookie is a portable bearer credential: a cookie earned
on one machine works from any other until it expires.

```yaml
security:
  auth:
    bind:
      client_ip: {ipv4_prefix: 24, ipv6_prefix: 64}
      user_agent: family
      headers: [accept-language]
      proxy_headers: [x-ja4]
```

- `client_ip` binds the network of the resolved client IP. If the section is present,
  even as `{}`, it enables the binding with the defaults shown. Prefixes are 0
  to 32 and 0 to 128. The resolved IP honors `server.trusted_proxies`, so that list must be correct.
- `client_ip.max_networks` accepts integers from 1 to 8, with default 1 preserving the
  legacy cookie format. Set it to 4 to remember up to four proven networks. Each new
  network still needs a solved challenge. Entries expire independently. A cookie with one
  algorithm uses the lower difficulty when its proven networks merge; cookies with several
  grants follow [challenge selection](policy.md#challenge-selection). A different bound
  User-Agent family starts a cookie. With several gateway instances, deploy the same version
  everywhere before raising this value: older instances reject the network form and
  challenge again. `rilgate_auth_network_merges_total` counts successful merges.
- `user_agent` is `full` for the exact header or `family` for the header
  without version numbers. A browser update keeps a `family` cookie valid. A
  different browser does not.
- `headers` lists client request headers, read on every request.
- `proxy_headers` lists headers that an edge proxy sets, such as a JA4 TLS fingerprint.
  They are read only when the immediate TCP peer is inside `server.trusted_proxies`. From any other
  peer they count as absent, so a client cannot choose their value.

Each list holds at most 16 distinct, valid header names. A missing header differs from
an empty one. Settings are also available as flags and variables, such as `--security-auth-bind-client-ip-ipv4-prefix`.
If you set either prefix, IP binding is enabled.

A cookie that does not match its binding is treated as absent. The client receives the
challenge and never a 403. `rilgate_auth_binding_mismatches_total` counts the event.

Clients whose network or browser changes, such as mobile and VPN users, solve again. The
binding is a keyed digest derived from the auth signing key. A change to that key makes
every bound client solve again.

## Proof of work

### Stratum pools and proxies

`pow.stratum_pool` configures the Stratum pools that RandomX challenges use in
both [verification modes](pow.md#verification-modes).

Set `pow.stratum_pool.pools` to a list of 1 to 8 pools. The gateway tries them
in order. Each entry requires a unique `name` and an `address`. Names use 1 to
64 lowercase ASCII letters, digits, hyphens or underscores. An address is
`HOST:PORT` or `[IPv6]:PORT`. It has no scheme, credentials or path.

`login.user` defaults to `x+{difficulty}` and `login.password` defaults to `x`.
Each field accepts zero or one `{difficulty}` placeholder; other braces are invalid.
Both fields receive the same decimal difficulty. After substitution, the user must
contain 1 to 256 bytes and the password 0 to 256 bytes. Omit the placeholder when
the pool sets difficulty. Environment references resolve first, and displayed
configuration hides both fields.

| Pool field | Default | Operation |
| --- | --- | --- |
| `tls.enabled` | `false` | Verify TLS from the gateway to the pool |
| `tls.server_name` | address host | Verify this DNS name or IP address |
| `tls.ca` | none | Trust a PEM CA file; otherwise use webpki roots |
| `proxies` | shared list | Replace `pow.stratum_pool.proxies`; `[]` connects directly |

Each proxy list has 0 to 8 entries. Each proxy requires a unique `name` and a
`url`. Proxy names follow the pool name rules. URLs use `socks5://HOST:PORT`,
`socks5h://HOST:PORT` or `http://HOST:PORT`, with no credentials, path, query or
fragment. Set `username` and `password` together, or omit both. Displayed
configuration masks URLs and credentials.

`socks5` resolves the pool host on the gateway. `socks5h` resolves it on the
proxy. `http` uses CONNECT. TLS verifies the pool certificate through the proxy.
Certificate verification is always on. HTTP response headers are limited to 8 KiB.

`failover.cooldown` defaults to `30s` and accepts `1s` to `10m`. A TCP connection,
proxy handshake or TLS handshake failure puts the proxy in cooldown. The gateway
then tries the next proxy. A login failure puts the pool in cooldown and selects
the next pool. If all entries of a list are in cooldown, the gateway tries them
in order. `timeout.connect` limits the transport phase and the login round trip
separately. The transport phase includes TCP, proxy and TLS handshakes.

`failover.probe_interval` is unset by default, so only requests try pools. Set it to
`1s` to `10m` to connect to and log in to every pool in the background at that interval.
A failed probe starts the same cooldown as a failed request, and a successful probe
ends the cooldown of that pool. Keep the interval below `failover.cooldown`, so a pool
that stays down stays in cooldown and requests do not wait for it. Each probe opens one
connection to each pool, so check the connection limits of public pools. The probe login
uses `pow.algorithms.randomx.difficulty.base`. Counters are
`rilgate_stratum_pool_probes_total{pool,outcome}` with `ok` and `failed` outcomes. Use
`--pow-stratum-pool-failover-probe-interval` or
`RILGATE_POW_STRATUM_POOL_FAILOVER_PROBE_INTERVAL` to set it.

`failover.timeout` limits the total connection time across all pools and proxies,
including login. It defaults to `15s` and accepts `1s` to `5m`. It must be at least
`timeout.connect`. Each phase uses the smaller of its timeout and the time left.
When the budget expires, the gateway stops and reports that all Stratum pools
are unavailable. A try that this budget stops does not start a pool or
proxy cooldown. A failure before the budget expires still starts the applicable
cooldown. Readiness probes keep the separate `server.operations.readiness_timeout` bound.
Use `--pow-stratum-pool-failover-timeout` or
`RILGATE_POW_STRATUM_POOL_FAILOVER_TIMEOUT` to set the budget.

The provider loads the TLS CA file once at startup. A missing or invalid CA file
stops startup with an error that names the pool.

Browser WebSocket sessions and pooled job connections share `sessions.max`
capacity (default 64, range 1 to 4096). `sessions.ttl` limits browser session
lifetime (default 15m). `sessions.max_per_client` defaults to 4 and accepts 1 to
4096 concurrent WebSocket sessions per client network. It is capped at
`sessions.max - 1` when total capacity exceeds one, so a network leaves room for
another client. With one total slot, only the total limit can apply. The network
uses the resolved IPv4 address or the IPv6 prefix from
`pow.rate_limit.client.ipv6_prefix`, including when proof rate limiting is disabled.
WebSocket closure releases both permits.

`sessions.share_idle_timeout` defaults to `5m` and accepts a positive duration
up to one year. A session closes if it submits no share during that interval.
Pool job notifications and browser ping frames do not extend the interval.
Choose an interval that accommodates the intended browsers' solve time.
`sessions.max_rejected_shares` defaults to 4 and accepts 1 to 100 total rejected
shares before closure. These scalars have flags and environment variables:
`--pow-stratum-pool-sessions-max-per-client` and
`RILGATE_POW_STRATUM_POOL_SESSIONS_MAX_PER_CLIENT`,
`--pow-stratum-pool-sessions-share-idle-timeout` and
`RILGATE_POW_STRATUM_POOL_SESSIONS_SHARE_IDLE_TIMEOUT`, and
`--pow-stratum-pool-sessions-max-rejected-shares` and
`RILGATE_POW_STRATUM_POOL_SESSIONS_MAX_REJECTED_SHARES`.

#### Indexed environment variables

Pool and proxy entries have no CLI flags. Use indexed variables or YAML:

```bash
RILGATE_POW_STRATUM_POOL_POOLS_0_NAME=local
RILGATE_POW_STRATUM_POOL_POOLS_0_ADDRESS=127.0.0.1:3333
RILGATE_POW_STRATUM_POOL_POOLS_0_LOGIN_USER=x+{difficulty}
RILGATE_POW_STRATUM_POOL_POOLS_0_PROXIES=
RILGATE_POW_STRATUM_POOL_POOLS_1_NAME=backup
RILGATE_POW_STRATUM_POOL_POOLS_1_ADDRESS=pool.example:443
RILGATE_POW_STRATUM_POOL_POOLS_1_TLS_ENABLED=true
RILGATE_POW_STRATUM_POOL_PROXIES_0_NAME=tunnel
RILGATE_POW_STRATUM_POOL_PROXIES_0_URL=socks5h://127.0.0.1:1080
```

| Variable prefix | Fields |
| --- | --- |
| `RILGATE_POW_STRATUM_POOL_POOLS_<N>_` | `NAME`, `ADDRESS`, `LOGIN_USER`, `LOGIN_PASSWORD`, `TLS_ENABLED`, `TLS_SERVER_NAME`, `TLS_CA`, `PROXIES` |
| `RILGATE_POW_STRATUM_POOL_PROXIES_<N>_` | `NAME`, `URL`, `USERNAME`, `PASSWORD` |
| `RILGATE_POW_STRATUM_POOL_POOLS_<N>_PROXIES_<M>_` | `NAME`, `URL`, `USERNAME`, `PASSWORD` |

Indexes start at 0 and have no gaps. A variable changes one field of the YAML
item with that index. The next index adds one item at the end. An unknown field
fails with the valid field list. Invalid values name their source variable.
An empty `POOLS_<N>_PROXIES` value sets an empty proxy list for that pool.
Shared settings keep their flags, including `--pow-stratum-pool-failover-cooldown`.

### HashWX

`pow.algorithms.hashwx` sets the cost of HashWX, the local CPU algorithm. Presets select
Fast explicitly, so select HashWX in a custom policy. HashWX is registered and its cost
settings are validated when a challenge rule selects it.

```yaml
pow:
  default_algorithm: hashwx
  algorithms:
    hashwx:
      nonces_per_seed: 65536
      difficulty:
        base: 610000
        score_step: 10
        max: 2440000
policy:
  default_action: challenge
```

| YAML path under `pow.algorithms.hashwx` | Default | Valid values |
| --- | ---: | --- |
| `nonces_per_seed` | 65536 | 463 to 1048576 |
| `difficulty.base` | 610000 | 1 to 2^40 |
| `difficulty.score_step` | 10 | Positive i32 |
| `difficulty.max` | 2440000 | `base` to 2^40 |

The defaults target about 2 seconds of work at score 0 on a mid-range phone, and about
8 seconds at the max. See [HashWX measurements](performance.md#hashwx-measurements).
Measure your own traffic before you raise them. `pow.challenge.ttl` controls the work
lifetime, so raise it together with a higher max.
[Challenge selection](policy.md#challenge-selection) describes how rule difficulty
overrides the score mapping.

Each setting has the corresponding CLI flag and environment variable:

| Flag | Environment variable |
| --- | --- |
| `--pow-algorithms-hashwx-nonces-per-seed` | `RILGATE_POW_ALGORITHMS_HASHWX_NONCES_PER_SEED` |
| `--pow-algorithms-hashwx-difficulty-base` | `RILGATE_POW_ALGORITHMS_HASHWX_DIFFICULTY_BASE` |
| `--pow-algorithms-hashwx-difficulty-score-step` | `RILGATE_POW_ALGORITHMS_HASHWX_DIFFICULTY_SCORE_STEP` |
| `--pow-algorithms-hashwx-difficulty-max` | `RILGATE_POW_ALGORITHMS_HASHWX_DIFFICULTY_MAX` |

`--pow-default-algorithm hashwx` and `RILGATE_POW_DEFAULT_ALGORITHM=hashwx`
select it for challenge actions that omit an algorithm. HashWX work is local.
It needs no `pow.stratum_pool` entry or dedicated verifier queue.

### Refresh

`pow.algorithms.refresh.max` sets the longest refresh delay in seconds. It limits the
`difficulty` of refresh rules and the delay that a refresh rule without a difficulty gets
from the score. The default is 10. The value must be from 1 to `pow.challenge.ttl` minus
10 seconds, because the presentation token must outlive the delay. Raise
`pow.challenge.ttl` to allow longer delays.

```yaml
pow:
  challenge:
    ttl: 2m
  algorithms:
    refresh:
      max: 60
```

The flag is `--pow-algorithms-refresh-max` and the environment variable is
`RILGATE_POW_ALGORITHMS_REFRESH_MAX`. See [the refresh algorithm](pow.md#refresh---delay-without-javascript).

### Dedicated RandomX verifier

`rilgate verifier` runs the RandomX hash service as a separate process for remote
verification with `pow.algorithms.randomx.verify.mode: gateway`. See
[RandomX hash location](pow.md#randomx-hash-location) for the hasher order and
configuration limits. See [Proof of work deployment](production.md#remote-randomx-verifier) for
the operator steps.


```sh
rilgate verifier config check --config /etc/rilgate/verifier.yml --strict
rilgate verifier config show --config /etc/rilgate/verifier.yml --defaults
rilgate verifier serve --config /etc/rilgate/verifier.yml
```

This command resolves only `environment`, `pow.algorithms.randomx.cache`,
`pow.algorithms.randomx.serve` and `server.operations.listen`, `.base_path` and `.metrics`.
It uses the same YAML loader, environment variables, flags and logging options
as the gateway. It needs no upstream URL, signing secret, policy or pool.
Configuration checks load TLS files but do not open a listener.

```yaml
server:
  operations:
    listen: 127.0.0.1:9091
    metrics: true
pow:
  algorithms:
    randomx:
      cache:
        idle_timeout: 30m
      serve:
        listen: 10.0.0.5:9443
        workers: 1
        queue: 64
        max_connections: 256
        tls:
          cert: /etc/rilgate/verifier.pem
          key: /etc/rilgate/verifier.key
          client_ca: /etc/rilgate/gateway-ca.pem
```

| Setting under `pow.algorithms.randomx.serve` | Default | Requirement |
| --- | --- | --- |
| `listen` | none | One socket address. Must differ from gateway and operations addresses. |
| `workers` | `1` | Must be `1`. Several workers are reserved for phase 2. |
| `queue` | `64` | `1` to `4096` admitted hash requests. |
| `max_connections` | `256` | `1` to `65536` hash connections. |
| `tls.cert`, `tls.key` | none | Both files are required in every environment. |
| `tls.client_ca` | none | Required in production. Authenticates gateway certificates. |

Each client certificate can hold half the admission limit, rounded down, with a
minimum of one request. Gateways that share one certificate share this half, so
give each gateway its own certificate. Requests without a client certificate use
only the total limit. Admission applies before the service reads a body.
Excess hash requests receive `503` with `Retry-After: 1`. Excess connections are
closed. The service accepts JSON bodies of at most 4 KiB.

The verifier listener serves only `POST /v1/randomx/hash` and `GET /v1/ready`.
The operations listener serves `GET /live`, `GET /ready` and, when metrics
are enabled, `GET /metrics`, below `server.operations.base_path`. These routes do not check an upstream or pool.
A cold worker is ready. A worker failure makes it not ready for one second.
The next hash can retry initialization. During shutdown, it stays not ready.
The verifier stops new hash connections and allows up to 30 seconds for active
requests to finish. Each operations listener has a separate limit of 16 connections.

Production rejects a missing client CA with
`verifier-serve-unauthenticated`. A public verifier address produces the
`verifier-serve-public` warning. Public operations addresses also produce a
warning. A gateway configuration with `serve` is rejected. Run a dedicated
verifier process; combined mode is reserved for phase 2.

## Challenge hooks

A policy step can select an external check by name. Rilgate presents a redirect or
an embedded widget and verifies its result with a declarative HTTP request.
`challenge_hooks` is a top-level map after `pow`. Changes require a restart.
The map has no `RILGATE_*` variable or flag. Scalar values support `${VARIABLE}`
expansion; use these references for secrets. `config show` redacts secrets.

```yaml
challenge_hooks:
  sso-check:
    presentation:
      mode: redirect
      url: "https://sso.example.com/rilgate/start?state={state}&return={callback}"
      result_param: code
    verify:
      request:
        url: https://sso.internal/rilgate/introspect
        encoding: json
        headers: {authorization: "Bearer {secrets.token}"}
        fields: {code: "{result}", ip: "{client_ip}"}
      accept:
        - {field: /active, equals: true}
    secrets: {token: ${RILGATE_SSO_TOKEN}}
```

| Setting | Default | Range and rules |
| --- | --- | --- |
| hook name | | `[a-z0-9][a-z0-9-]{0,31}`, at most 16 hooks |
| `params` | `{}` | Map of string, number or boolean. Keys match `[a-z0-9_]{1,32}`. Public: browser templates can use it |
| `secrets` | `{}` | Map of secret strings. Redacted by `config show`. Keys match `[a-z0-9_]{1,32}`. Only verification templates can use it |
| `grant_ttl` | `security.auth.ttl` | Whole seconds from `1m` to `security.auth.ttl` |
| `presentation` | | Required. See [presentation](#hook-presentation) |
| `verify` | | Required. See [verification](#hook-verification) |
| `unavailable` | `action: deny` | See [unavailable hooks](#unavailable-hooks) |

### Hook templates

A template is a string with placeholders in single braces. `{{` writes `{` and `}}` writes `}`.

| Placeholder | Browser templates | Verification templates |
| --- | --- | --- |
| `{challenge_id}`, `{host}`, `{locale}` | yes | yes |
| `{params.<key>}` | yes | yes |
| `{state}`, `{callback}` | redirect `url` only | no |
| `{client_ip}`, `{user_agent}` | no | yes |
| `{verification_id}` | no | yes |
| `{result}` | no | yes |
| `{secrets.<key>}` | no | yes |

- A placeholder that is not allowed in its context, or an unknown `params` or
  `secrets` key, is a configuration error.
- A template that is exactly one placeholder keeps the type of its value, so
  `"{params.min_score}"` stays a number. Other templates produce strings.
- The value is escaped for its context: percent-encoding in URLs, form encoding
  in `form` bodies, JSON strings in `json` bodies and widget arguments. A header
  value that is not a valid HTTP header value makes the verification fail.
- `{client_ip}` is an empty string when the client address is unknown.
- `{verification_id}` is a UUID that one verification keeps for all its attempts.
  Use it as an idempotency key.
- A `form` or `json` field whose value is an empty string is not sent.
- `{callback}` is `https://<host><base_path>/api/hook/callback`, with `http` in
  the development environment.
- `{state}` is the presentation token of the hook step.

### Hook presentation

`presentation.mode` selects how the browser produces a result. Both modes use
absolute `https` URL templates; `http` is accepted in development.

A redirect hook requires `url` and accepts `result_param`, which defaults to
`result`. The parameter name has 1 to 64 letters, digits, dots, hyphens or
underscores and must differ from `state`. The service returns the browser to
`{callback}` with `state` and the result parameter. GET and HEAD HTML requests
receive `302`, `Location` and `Cache-Control: no-store`. Other requests use the
configured challenge response with the hook URL in the challenge URL header.
A redirect after another step appears in `next.hook.url`.

An embed hook sets exactly one of `widget` and `script`. The challenge page loads
its script and gets a result in the page. The public bootstrap contains the
rendered settings for the current hook and negotiated locale.

| Widget setting | Rules |
| --- | --- |
| `script` | Required absolute script URL template |
| `onload` | Optional load callback query parameter, 1 to 32 letters, digits or underscores. The page adds a generated global function name and waits for that function to run |
| `call` | Required dotted path of 1 to 4 JavaScript identifiers, each matching `[A-Za-z_$][A-Za-z0-9_$]*`. Resolved through own properties of `window`, with the owning object as `this` |
| `args` | Required JSON list, at most 8 entries and nesting depth 4. Strings are browser templates |
| `returns` | `callback` (default) requires the exact string `$result` in `args`; `promise` forbids it and resolves to a nonempty string |
| `integrity` | Optional Subresource Integrity value, applied with anonymous cross-origin loading |

Without `onload`, the page waits until `call` resolves to a function. The exact
argument strings `$container`, `$result`, `$error` and `$expired` become a child
container, a result callback, and callbacks that render the widget again.
Arguments are copied deeply for each render. A rejected promise or an empty
result renders again, with at most five renders for one result.

`script` has a required `src` URL template and optional `integrity`. It registers
an adapter with `window.PowClient.registerHook(name, adapter)`; registering the
same name twice throws an error. The runtime calls the adapter as follows:

```js
window.PowClient.registerHook("sso-check", {
  mount({ container, params, challengeId, locale, signal }) {
    return Promise.resolve(result);
  },
});
```

`mount` receives a child container, all public `params`, the presentation
`challengeId`, the document locale and an `AbortController` signal that aborts
when the page leaves. It returns a nonempty string or a promise of that result.
Browser templates cannot read secrets, client IP, user agent or verification results.

`presentation.csp` adds sources to the CSP of a challenge page whose step list
contains that hook. The page runs later steps without a reload, so a page that
starts with a proof-of-work step already allows the widget of a later hook step.
It permits `script-src`, `style-src`, `img-src`, `font-src`,
`connect-src` and `frame-src`, with at most 16 sources each. A source has an
`https` scheme (`http` in development), a host with an optional `*.` prefix,
an optional port, and an optional path ending in `/`. Credentials, queries,
fragments, whitespace, semicolons and commas are invalid. The script URL must
match a `script-src` source: equal schemes and ports, equal hosts or a subdomain
matching `*.host`, and a URL path with the source path as its prefix. Hook
sources follow `site.content_security_policy.extra_sources`; `frame-src` is
present only when the hook supplies frame sources.

Built-in presets use these generic settings. Each needs `params.site_key` and
`secrets.secret_key`. Merge a preset into a hook definition:

```yaml
challenge_hooks:
  captcha:
    <<: !include builtin:hooks/turnstile.yml
    params: {site_key: ...}
    secrets: {secret_key: "${RILGATE_TURNSTILE_SECRET_KEY}"}
```

| Preset | Widget | Verification checks |
| --- | --- | --- |
| `vigrise-captcha.yml` | `vigriseCaptcha.render`, `cData` set to `{challenge_id}` | `success`, `hostname` equals `{host}`, `cdata` equals `{challenge_id}`. Sends `idempotency_key: {verification_id}` and retries attempt timeouts. Add the protected host to the hostnames of your ViGrise captcha site |
| `turnstile.yml` | `turnstile.render`, `cData` set to `{challenge_id}` | `success`, `hostname` equals `{host}`, `cdata` equals `{challenge_id}`. Sends `idempotency_key: {verification_id}` and retries attempt timeouts |
| `hcaptcha.yml` | `hcaptcha.render` with `recaptchacompat=off` | `success`. Sends `sitekey`. hCaptcha documents that `hostname` is not for authentication |
| `recaptcha-v2.yml` | `grecaptcha.render` | `success`, `hostname` equals `{host}` |
| `recaptcha-v3.yml` | `grecaptcha.execute`, `returns: promise` | `success`, `hostname` equals `{host}`, `action` equals `{params.action}`, `score` at least `{params.min_score}`. Defaults `action: rilgate`, `min_score: 0.5` |

Use `!include builtin:hooks/<name>.yml` for the selected preset. Provider test keys
return fixed `hostname` and `cdata` values, so the corresponding checks reject
them on other hosts.

The challenge page is served on the application host. An embedded hook script
runs with the origin of the application. The access cookie is `HttpOnly`, so the
script cannot read it, but it can call the application on that page. Use only
providers that you trust with that access.

### Hook verification

Rilgate sends one declarative HTTP request to check the result.

```yaml
verify:
  request:
    method: POST
    url: https://challenges.cloudflare.com/turnstile/v0/siteverify
    encoding: form
    headers: {}
    fields:
      secret: "{secrets.secret}"
      response: "{result}"
      remoteip: "{client_ip}"
  accept:
    - {field: /success, equals: true}
    - {field: /hostname, equals: "{host}"}
    - {field: /cdata, equals: "{challenge_id}"}
  timeout: 5s
  attempt_timeout: 2s
  retry: {attempts: 3, backoff: 200ms}
```

| Setting | Default | Range and rules |
| --- | --- | --- |
| `request.method` | `POST` | `POST` or `GET`. `GET` sends `fields` in the query |
| `request.url` | | Absolute `https` URL template (`http` in development) |
| `request.encoding` | `form` | `form` or `json` |
| `request.headers` | `{}` | At most 16 headers, templates allowed |
| `request.fields` | `{}` | At most 32 string, number or boolean fields, templates allowed |
| `accept` | | 1 to 16 conditions. Every condition must hold |
| `timeout` | `5s` | `100ms` to `30s`. Deadline for all attempts |
| `attempt_timeout` | `2s` | `100ms` to `timeout` |
| `retry.attempts` | `3` | `1` to `5` attempts in total |
| `retry.backoff` | `200ms` | `10ms` to `5s`. Doubles after each attempt, with full jitter |
| `retry.on_timeout` | `false` | `true` also retries an attempt timeout. Set it only when the request sends an idempotency key, such as `{verification_id}` |

An `accept` condition has a `field` (JSON Pointer) and one operator: `equals`
(scalar or template), `in` (list of scalars), `min` or `max` (number or a
one-placeholder template that resolves to a number). A missing field fails the
condition.

Verification request URLs, headers, fields and acceptance operands use verification
templates. The HTTP client uses rustls, sends no cookies, follows no redirects and reads at
most 16 KiB of JSON with a nesting depth of at most 32. The browser `result` has
at most 8192 bytes.

| Outcome | Condition |
| --- | --- |
| `pass` | 2xx response, valid JSON and every `accept` condition holds |
| `fail` | 2xx response with valid JSON where a condition fails, or a 4xx status other than 429 |
| `unavailable` | All attempts end in a retryable error, an attempt timeout, the deadline, invalid JSON or a body over the limit |

Retryable errors are a connection or TLS failure before a response and
the statuses 429, 502, 503 and 504. A `Retry-After` value is used when it fits in
the deadline. Without `retry.on_timeout`, an attempt timeout is not retried,
because the provider may already have consumed a single-use result, and the
outcome is `unavailable`.

### Unavailable hooks

```yaml
unavailable:
  action: fallback      # deny (default) | fallback
  fallback: {algorithm: fast, difficulty: 4}
  grant: while_unavailable   # while_unavailable | until_expiry
  after: 3
  recheck: 30s
```

| Setting | Default | Rules |
| --- | --- | --- |
| `action` | `deny` | `fallback` requires `fallback` |
| `fallback` | | An enabled `fast` or `hashwx` step. Fast difficulty is `1..64`; HashWX difficulty is `1..2^40` |
| `grant` | `while_unavailable` | See below |
| `after` | `3` | `1` to `100` consecutive `unavailable` outcomes mark the hook unavailable on this instance |
| `recheck` | `30s` | `1s` to `1h`. Time before the gate presents the hook again |

- With `action: deny`, a verification with the outcome `unavailable` returns
  `503` with `{"code": "hook_unavailable"}` and `Retry-After: 1`. The page shows
  the `unavailable` state and its retry control.
- With `action: fallback`, the same response contains `next` with the fallback
  step, so the page starts the fallback proof without a reload. Receipt exchange
  applies the hook label only when the receipt matches the presented fallback algorithm
  and verification mode and meets its difficulty. While the hook is
  marked unavailable, the gate presents the fallback step directly. After
  `recheck`, the gate presents the hook again. A `pass` or `fail` outcome marks
  the hook available. An `unavailable` outcome restarts `recheck`.
- `grant: while_unavailable` accepts the fallback grant for the hook step only
  while the hook is marked unavailable. When the hook works again, the client
  gets the hook step on its next request.
- `grant: until_expiry` accepts the fallback grant until it expires.
- The availability state belongs to each instance and is not shared.

## Signals and policy

The `signals` group defines IP sets, ASN sets, GeoIP databases, DNS checks, the honeypot
and counters. The `policy` group defines the rules, thresholds and score that use them.
See [signals](signals.md) and [custom evaluation](policy.md#custom-evaluation) for
the settings, and [conditions](policy.md#conditions) for the rule grammar. Reload both
groups with the [policy reload](#reloading-the-policy).
