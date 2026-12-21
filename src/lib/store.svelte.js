import { api, onJob } from "./api.js";

/** App-wide reactive state (Svelte 5 runes). */
export const app = $state({
  info: null, // get_state()
  job: null, // last job event
  toast: null,
  view: "categories",
  onboarding: false, // first run: show the welcome steps instead of the app shell
  query: "", // text search
  categories: [],
  version: 0, // bump to make views reload after edits / jobs
});

export async function refresh() {
  try {
    const first = !app.info;
    app.info = await api.state();
    if (first) app.onboarding = !app.info.overview.sources.length && !app.info.job;
    app.categories = await api.categories();
  } catch (e) {
    toast(String(e), true);
  }
  app.version++;
}

let toastTimer;
export function toast(text, error = false) {
  app.toast = { text, error };
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (app.toast = null), error ? 7000 : 3500);
}

/** Run an action, show errors as toasts, refresh afterwards. */
export async function act(fn, okText) {
  try {
    const r = await fn();
    if (okText) toast(okText);
    await refresh();
    return r;
  } catch (e) {
    toast(String(e), true);
    throw e;
  }
}

let lastRefresh = 0;
onJob((ev) => {
  app.job = ev;
  if (ev.finished) {
    if (ev.error) toast(ev.error, true);
    else if (ev.message) toast(ev.message);
    refresh();
  } else if (Date.now() - lastRefresh > 4000 && ev.phase === "index") {
    // let grids fill in while indexing
    lastRefresh = Date.now();
    refresh();
  }
});

export const categoryName = (key) => app.categories.find((c) => c.key === key)?.name ?? key ?? "—";
