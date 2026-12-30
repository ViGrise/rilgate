import { test, expect } from "@playwright/test";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, readFile, writeFile, rm } from "node:fs/promises";
import { createServer, request } from "node:http";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";

const root = process.env.RILGATE_PROJECT_ROOT || resolve(import.meta.dirname, "../..");
let origin, provider, gateway, directory, base, proxy, proxyServer;
let verifications = [];

// Stands in for the ViGrise captcha widget: the loader draws a frame of the widget domain,
// and the frame posts the result back. A token carries the site key, the cData and the host of
// the page, which the verification stand-in reads back.
const captchaWidget = `const widgetOrigin = new URL(document.currentScript.src).origin;
let renders = 0;
window.vigriseCaptcha = {render(el, o) {
  const frame = document.createElement("iframe");
  frame.dataset.render = ++renders;
  frame.src = widgetOrigin + "/v1/frame?sitekey=" + encodeURIComponent(o.sitekey);
  window.addEventListener("message", (event) => {
    if (event.origin === widgetOrigin && event.source === frame.contentWindow) {
      o.callback(btoa(JSON.stringify(
        {sitekey: o.sitekey, cdata: o.cData, hostname: location.hostname})));
    }
  });
  el.appendChild(frame);
}};`;

const captchaFrame = `<!doctype html>
<button id="captcha-check" onclick="parent.postMessage('solved', '*')">Verify</button>`;

// Answers as the ViGrise captcha verification API does. The first request gets no answer, the
// second names another host and the third another cData.
function siteverify(fields) {
  const attempt = verifications.push(fields);
  if (attempt === 1) return;
  const refused = (code) => ({ success: false, "error-codes": [code] });
  if (!fields.secret) return refused("missing-input-secret");
  if (fields.secret !== "sps_test") return refused("invalid-input-secret");
  if (!fields.response) return refused("missing-input-response");
  const token = JSON.parse(Buffer.from(fields.response, "base64").toString());
  if (token.sitekey !== "spk_test") return refused("invalid-input-response");
  return {
    success: true,
    challenge_ts: new Date().toISOString(),
    hostname: attempt === 2 ? "other.test" : token.hostname,
    action: "",
    cdata: attempt === 3 ? "another-challenge" : token.cdata,
    "error-codes": [],
  };
}

async function readForm(req) {
  let body = "";
  for await (const chunk of req) body += chunk;
  return Object.fromEntries(new URLSearchParams(body));
}

async function listen(server) {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return server.address().port;
}

async function stop() {
  for (const server of [origin, provider, proxyServer]) {
    server?.closeAllConnections();
    server?.close();
  }
  if (gateway && gateway.exitCode === null) {
    const exited = once(gateway, "exit");
    const deadline = setTimeout(() => gateway.kill("SIGKILL"), 5000);
    gateway.kill("SIGTERM");
    try {
      await exited;
    } finally {
      clearTimeout(deadline);
    }
  }
  if (directory) await rm(directory, { recursive: true, force: true });
}

test.beforeAll(async () => {
  try {
    directory = await mkdtemp(join(tmpdir(), "rilgate-hook-browser-"));
    origin = createServer((_req, res) => {
      res.writeHead(200, { "content-type": "text/html" });
      res.end("<h1>Protected origin</h1>");
    });
    const originPort = await listen(origin);
    provider = createServer(async (req, res) => {
      const url = new URL(req.url, "http://127.0.0.1");
      if (req.method === "GET" && url.pathname === "/widget.js") {
        res.writeHead(200, { "content-type": "text/javascript" });
        res.end(`window.fakeCheck = {render(el, o) {
          const button = document.createElement("button");
          button.id = "fake-check";
          button.textContent = "Complete check";
          button.addEventListener("click", () => o.callback("pass-token"));
          el.appendChild(button);
        }};
        window[${JSON.stringify(url.searchParams.get("onload"))}]();`);
      } else if (req.method === "GET" && url.pathname === "/v1/widget.js") {
        res.writeHead(200, { "content-type": "text/javascript" });
        res.end(captchaWidget);
      } else if (req.method === "GET" && url.pathname === "/v1/frame") {
        res.writeHead(200, { "content-type": "text/html" });
        res.end(captchaFrame);
      } else if (req.method === "POST" && url.pathname === "/v1/captcha/siteverify") {
        const answer = siteverify(await readForm(req));
        if (!answer) return;
        res.writeHead(200, { "content-type": "application/json" });
        res.end(JSON.stringify(answer));
      } else if (req.method === "POST" && url.pathname === "/verify") {
        const { response } = await readForm(req);
        res.writeHead(200, { "content-type": "application/json" });
        res.end(JSON.stringify({ success: response === "pass-token" }));
      } else {
        res.writeHead(404);
        res.end();
      }
    });
    const providerPort = await listen(provider);
    const reservation = createServer();
    const port = await listen(reservation);
    const operationsReservation = createServer();
    const operationsPort = await listen(operationsReservation);
    await new Promise((resolve) => operationsReservation.close(resolve));
    await new Promise((resolve) => reservation.close(resolve));
    // A page on a default port has a host without a port, which is what the verification API
    // names. The proxy gives the gateway and the widget such hosts.
    proxyServer = createServer((req, res) => {
      const url = new URL(req.url);
      const forwarded = request(
        {
          host: "127.0.0.1",
          port: url.hostname === "widget.test" ? providerPort : port,
          method: req.method,
          path: url.pathname + url.search,
          headers: req.headers,
        },
        (response) => {
          res.writeHead(response.statusCode, response.headers);
          response.pipe(res);
        },
      );
      forwarded.on("error", () => res.destroy());
      req.pipe(forwarded);
    });
    proxy = `http://127.0.0.1:${await listen(proxyServer)}`;
    const preset = await readFile(join(root, "config/hooks/vigrise-captcha.yml"), "utf8");
    await writeFile(
      join(directory, "vigrise-captcha.yml"),
      preset
        .replaceAll("https://56584247.xyz", "http://widget.test")
        .replaceAll("https://site-protection-api.vigrise.com", `http://127.0.0.1:${providerPort}`),
    );
    const configPath = join(directory, "hooks.yml");
    await writeFile(
      configPath,
      `environment: development
server:
  listen: "127.0.0.1:${port}"
  operations:
    listen: "127.0.0.1:${operationsPort}"
  upstream:
    url: "http://127.0.0.1:${originPort}"
security:
  secret: browser-test-proof-key-with-at-least-32-bytes
challenge_hooks:
  captcha:
    <<: !include vigrise-captcha.yml
    params: {site_key: spk_test}
    secrets: {secret_key: sps_test}
  fake:
    presentation:
      mode: embed
      widget:
        script: http://127.0.0.1:${providerPort}/widget.js
        onload: onload
        call: fakeCheck.render
        args: [$container, {callback: $result}]
      csp:
        script-src: [http://127.0.0.1:${providerPort}/]
    verify:
      request:
        url: http://127.0.0.1:${providerPort}/verify
        fields: {response: "{result}"}
      accept: [{field: /success, equals: true}]
policy:
  rules:
    - name: captcha
      when: {path: {prefix: /captcha}}
      action: challenge
      challenge:
        steps: [{hook: captcha}]
    - name: protected
      when: {path: {prefix: /}}
      action: challenge
      challenge:
        steps: [{algorithm: fast, difficulty: 1}, {hook: fake}]
`,
    );
    const environment = Object.fromEntries(
      Object.entries(process.env).filter(
        ([key]) => !/^(RILGATE_|POW_|UPSTREAM_|WEB_|SERVE_|ENV$|APP_ENV$|CONFIG$|PORT$)/.test(key),
      ),
    );
    gateway = spawn(
      process.env.RILGATE_BINARY || join(root, "target/debug/rilgate"),
      ["--config", configPath],
      { cwd: directory, env: environment, stdio: ["ignore", "ignore", "pipe"] },
    );
    let errors = "";
    gateway.stderr.on("data", (chunk) => {
      errors = (errors + chunk).slice(-8192);
    });
    for (let attempt = 0; ; attempt++) {
      try {
        const ready = await fetch(`http://127.0.0.1:${operationsPort}/api/ready`, {
          signal: AbortSignal.timeout(500),
        });
        if (ready.ok) break;
      } catch {
        /* Startup is asynchronous. */
      }
      if (attempt >= 100 || gateway.exitCode !== null) {
        throw new Error(`Gateway did not become ready: ${errors}`);
      }
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    base = `http://127.0.0.1:${port}`;
  } catch (error) {
    await stop();
    throw error;
  }
});

test.afterAll(stop);

test("Fast proof and embedded widget grant access to the origin", async ({ page }) => {
  await page.goto(base + "/");
  await expect(page.locator("#fake-check")).toBeVisible({ timeout: 45_000 });
  await page.locator("#fake-check").click();
  await expect(page.getByRole("heading", { name: "Protected origin" })).toBeVisible();
});

test("ViGrise captcha preset grants access for a result of this host and challenge", async ({
  browser,
}) => {
  const context = await browser.newContext({ proxy: { server: proxy } });
  const page = await context.newPage();
  verifications = [];
  await page.goto("http://shop.test/captcha");
  for (const render of [1, 2, 3]) {
    const frame = page.frameLocator(`iframe[data-render="${render}"]`);
    await frame.locator("#captcha-check").click({ timeout: 20_000 });
  }
  await expect(page.getByRole("heading", { name: "Protected origin" })).toBeVisible();
  await context.close();

  const [unanswered, repeat, ...later] = verifications;
  expect(later).toHaveLength(2);
  expect(unanswered.idempotency_key).toBeTruthy();
  expect(repeat).toEqual(unanswered);
  expect(unanswered.remoteip).toBe("127.0.0.1");
});
