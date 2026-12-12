function markLoadFailed() {
  document.documentElement.className += " pow-load-failed";
}

function notifyVerified() {
  const message = { type: `${window.POW_BRAND_ID}:verified` };
  if (window.parent !== window) window.parent.postMessage(message, location.origin);
  if (window.opener) window.opener.postMessage(message, location.origin);
}

async function main() {
  if (!window.PowClient) {
    markLoadFailed();
    return;
  }
  const { state, jsonFetch, endpoint } = window.PowClient;
  window.PowClient.once(document.querySelector("#retry"), "click", () => location.reload());
  if (navigator.cookieEnabled === false) {
    state("cookies");
    return;
  }
  // The gateway served the page over the proof API quota; the page waits out the quota delay.
  if (typeof window.POW_RETRY_AFTER === "number") {
    throw window.PowClient.httpError(429, {}, String(window.POW_RETRY_AFTER));
  }
  // The gateway found that this browser already holds every step, so no proof is needed.
  if (window.POW_EMBEDDED && window.POW_VERIFIED) {
    state("success");
    notifyVerified();
    return;
  }
  state("preparing");
  const config = await jsonFetch(endpoint("/api/client-config"), { retries: 2 });
  let algorithm;
  let hookRan = false;
  for (;;) {
    window.PowClient.showStep();
    if (window.POW_METHOD === "hook") {
      hookRan = true;
      await window.PowClient.runHook(window.POW_HOOK);
    } else {
      if (hookRan) {
        document.documentElement.classList.remove("pow-hook");
        const container = document.querySelector("#hook-container");
        if (container) container.hidden = true;
        hookRan = false;
      }
      algorithm = window.POW_ALGORITHM;
      if (config.algorithms && !config.algorithms.some((entry) => entry.id === algorithm)) {
        throw new Error(`PoW algorithm is not enabled: ${algorithm}`);
      }
      await window.PowClient.algorithm(algorithm).run(config);
    }
    const next = window.PowClient.takeNext();
    if (!next) break;
    window.POW_PRESENTATION_TOKEN = next.presentation_token;
    window.POW_METHOD = next.method;
    window.POW_HOOK = next.hook || null;
    if (next.method === "pow") {
      window.POW_ALGORITHM = next.algorithm;
      window.POW_SOLVER_MODULE_URL = next.solver_module_url;
    }
    if (next.method === "hook" && next.hook.mode === "redirect") {
      location.assign(next.hook.url);
      return;
    }
    window.POW_STEP = next.step;
    window.POW_STEPS = next.steps;
    state("preparing");
  }
  const session = await jsonFetch(endpoint("/api/session"), { retries: 2 });
  if (session.authenticated !== true) {
    state("cookies");
    return;
  }
  state("success");
  if (window.POW_EMBEDDED) {
    notifyVerified();
  } else {
    // The delay lets the browser show the success state before the reload.
    setTimeout(() => location.reload(), 300);
  }
}

main().catch((error) => {
  if (error && error.name === "PageReload") return;
  console.error(error);
  const client = window.PowClient;
  if (!client) {
    markLoadFailed();
    return;
  }
  let name = "failed";
  if (/deadline exceeded|^(RandomX|HashWX) challenge expired/i.test(error.message))
    name = "expired";
  else if (error instanceof TypeError) name = "network";
  else if (error.status === 429) name = "limited";
  else if (error.status === 503) name = "unavailable";
  else if (error.code === "unsupported_browser") name = "unsupported";
  else if (error.code === "asset_blocked") name = "blocked";
  client.state(name);
  if (name === "limited") {
    const seconds = error.retryAfterSeconds;
    // biome-ignore lint/suspicious/noGlobalIsFinite: Number.isFinite is unavailable in legacy browsers
    if (typeof seconds === "number" && isFinite(seconds) && seconds > 0) {
      client.status(
        client.t("challenge.state.limited.status", "Too many requests (429)") + error.retryAfter,
      );
      // The status text promises another attempt after the server's delay.
      setTimeout(() => location.reload(), seconds * 1000);
    } else {
      const retry = document.querySelector("#retry");
      if (retry) retry.hidden = false;
    }
  }
});

window.addEventListener("pageshow", (event) => {
  if (event.persisted) location.reload();
});
