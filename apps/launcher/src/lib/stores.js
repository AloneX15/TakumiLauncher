import { writable, get } from 'svelte/store';
import { invoke, listen } from './api.js';
import { detectLanguage, setLocale, tr } from './i18n.js';

/** Change the interface language now and remember it (also for the backend's messages). */
export async function changeLanguage(language) {
  await setLocale(language);
  settingsView.update((view) => view && { ...view, settings: { ...view.settings, language } });
  await attempt(invoke('set_language', { language }));
}

const MAX_LOG_LINES = 3000;

export const instances = writable([]);
export const accounts = writable({ accounts: [], active: null });
/** `{ settings, microsoft_login_available }` */
export const settingsView = writable(null);
export const appInfo = writable(null);
/** Signed-in Takumi account: `{ username, email, role }` or null. */
export const session = writable(null);
/** Newer launcher release: `{ version, notes, download_url, page_url }` or null. */
export const launcherUpdate = writable(null);
/** Instance id -> `{ stage, progress }` while preparing or running. */
export const launches = writable({});
/** Instance id -> array of console lines. */
export const logs = writable({});
export const toasts = writable([]);
/**
 * Pending Microsoft sign-in, or null: `{ url, verifying }` in the browser (`verifying` once the player is
 * back from Microsoft's page), or `{ user_code, verification_uri }` with a code.
 */
export const microsoftLogin = writable(null);

let toastId = 0;
export function toast(message, kind = 'info') {
  const id = ++toastId;
  toasts.update((list) => [...list, { id, message: String(message), kind }]);
  setTimeout(() => dismissToast(id), kind === 'error' ? 9000 : 4000);
}

export function dismissToast(id) {
  toasts.update((list) => list.filter((t) => t.id !== id));
}

/** Run a backend call, showing failures as an error toast. */
export async function attempt(promise) {
  try {
    return await promise;
  } catch (error) {
    toast(error, 'error');
    return undefined;
  }
}

/** The offline profile follows the Takumi account, so the list changes with the session. */
export async function refreshAccounts() {
  const list = await attempt(invoke('list_accounts'));
  if (list) accounts.set(list);
}

export async function refreshInstances() {
  const list = await attempt(invoke('list_instances'));
  if (list) instances.set(list);
  refreshPrivate();
}

/**
 * Private (event) instances of the signed-in Takumi user, from the website:
 * `{ list, error }`. `list` is null until loaded; on error the last list is kept.
 */
export const privateInstances = writable({ list: null, error: null });

export async function refreshPrivate() {
  try {
    const list = await invoke('list_private_instances');
    privateInstances.set({ list, error: null });
    // That call reached the website, so it doubles as the connection heartbeat.
    webStatus.update((current) => ({ ...current, status: 'connected', checking: false }));
  } catch (error) {
    privateInstances.update((current) => ({ ...current, error: String(error) }));
    checkWeb();
  }
}

/**
 * Connection with the Takumi website, shown by the colour of the Takumi logo:
 * `{ status: 'unknown' | 'connected' | 'unreachable' | 'error', latency_ms, message, checking }`.
 * Checked at start-up, when the window regains focus or the network changes, when the user clicks the logo,
 * and kept fresh by the private-instance refresh above; no timer of its own.
 */
export const webStatus = writable({ status: 'unknown', checking: false });

let webCheck = null;
export function checkWeb() {
  webCheck ??= (async () => {
    webStatus.update((current) => ({ ...current, checking: true }));
    let result;
    try {
      result = await invoke('check_web_connection');
    } catch (error) {
      result = { status: 'error', message: String(error) };
    }
    webStatus.set({ ...(result ?? { status: 'error' }), checking: false, checkedAt: new Date() });
    webCheck = null;
  })();
  return webCheck;
}

/**
 * Mandatory updates published while a private instance is running:
 * instance id -> `{ version, grace_minutes, deadline, notes }`. Cleared when the game exits.
 */
export const privateUpdates = writable({});

/** Close the running game of a private instance and start it again, updated. */
export async function restartPrivate(id) {
  try {
    await invoke('restart_private_instance', { id });
    toast(tr('toast.restartingToUpdate'), 'info');
  } catch (error) {
    toast(error, 'error');
  }
}

/** Download or update a private instance without starting it. */
export async function syncPrivate(id) {
  launches.update((all) => ({ ...all, [id]: { stage: 'sync', progress: null } }));
  try {
    await invoke('sync_private_instance', { id });
    toast(tr('toast.privateUpToDate'), 'success');
  } catch (error) {
    endLaunch(id);
    toast(error, 'error');
  }
  await refreshInstances();
}

export async function launch(id) {
  logs.update((all) => ({ ...all, [id]: [] }));
  launches.update((all) => ({ ...all, [id]: { stage: 'auth', progress: null } }));
  try {
    await invoke('launch_instance', { id });
  } catch (error) {
    endLaunch(id);
    toast(error, 'error');
  }
}

export function stop(id) {
  return attempt(invoke('stop_instance', { id }));
}

function endLaunch(id) {
  launches.update((all) => {
    const next = { ...all };
    delete next[id];
    return next;
  });
}

// Game output arrives line by line; batch it so a chatty game does not
// trigger a re-render per line.
const pendingLines = new Map();
let flushScheduled = false;
/** Instance id -> first sequence number not yet in the console (lower ones came with `get_logs`). */
const nextSeq = new Map();

function queueLine(id, line, seq) {
  if (seq < (nextSeq.get(id) ?? 0)) return;
  nextSeq.set(id, seq + 1);
  if (!pendingLines.has(id)) pendingLines.set(id, []);
  pendingLines.get(id).push(line);
  if (!flushScheduled) {
    flushScheduled = true;
    setTimeout(flushLines, 150);
  }
}

function flushLines() {
  flushScheduled = false;
  logs.update((all) => {
    const next = { ...all };
    for (const [id, lines] of pendingLines) {
      const merged = [...(next[id] ?? []), ...lines];
      next[id] = merged.length > MAX_LOG_LINES ? merged.slice(-MAX_LOG_LINES) : merged;
    }
    return next;
  });
  pendingLines.clear();
}

/**
 * While minimized the UI is suspended and the game output stays in the backend: take the whole console
 * again, and the state of the launches, when the window comes back.
 */
async function resync() {
  const running = (await attempt(invoke('running_instances'))) ?? [];
  launches.update((all) => {
    const next = {};
    for (const id of running) next[id] = all[id] ?? { stage: 'running', progress: null };
    return next;
  });
  const ids = new Set([...Object.keys(get(logs)), ...running]);
  await Promise.all(
    [...ids].map(async (id) => {
      const snapshot = await attempt(invoke('get_logs', { id }));
      if (!snapshot) return;
      pendingLines.delete(id);
      nextSeq.set(id, snapshot.next);
      logs.update((all) => ({ ...all, [id]: snapshot.lines }));
    }),
  );
  refreshInstances();
}

function instanceName(id) {
  return get(instances).find((i) => i.id === id)?.name ?? tr('toast.theGame');
}

/** Load initial data and subscribe to backend events. */
export async function init() {
  await Promise.all([
    listen('launch-status', ({ instance_id, stage, progress }) => {
      launches.update((all) => ({ ...all, [instance_id]: { stage, progress } }));
    }),
    listen('launch-log', ({ instance_id, line, seq }) => queueLine(instance_id, line, seq)),
    listen('launcher-resumed', () => resync()),
    listen('private-update', (update) => {
      privateUpdates.update((all) => ({ ...all, [update.instance_id]: update }));
      toast(
        tr('toast.mandatoryUpdate', { name: instanceName(update.instance_id) }),
        'error',
      );
      refreshPrivate();
    }),
    listen('launch-exit', ({ instance_id, code, error }) => {
      endLaunch(instance_id);
      privateUpdates.update(({ [instance_id]: _, ...rest }) => rest);
      // The backend writes the matching `[Launcher]` line to the console.
      if (error) {
        toast(error, 'error');
      } else if (code !== null && code !== 0) {
        toast(tr('toast.gameCrashed', { name: instanceName(instance_id), code }), 'error');
      }
      refreshInstances();
    }),
    listen('auth-verifying', () => {
      microsoftLogin.update((login) => login && { ...login, verifying: true });
    }),
    listen('auth-done', (updated) => {
      microsoftLogin.set(null);
      accounts.set(updated);
      // On the start screen the sign-in card already says so, and the player is not in yet.
      if (get(session)) toast(tr('toast.signedIn'), 'success');
    }),
    // The session is shown from cache at start-up and checked in the background.
    listen('session-changed', (updated) => {
      session.set(updated);
      refreshPrivate();
    }),
    listen('session-ended', () => {
      session.set(null);
      toast(tr('toast.sessionEnded'), 'error');
    }),
    listen('auth-error', (error) => {
      microsoftLogin.set(null);
      toast(error, 'error');
    }),
  ]);

  const [info, accountList, settings, running, current] = await Promise.all([
    attempt(invoke('get_app_info')),
    attempt(invoke('list_accounts')),
    attempt(invoke('get_settings')),
    attempt(invoke('running_instances')),
    attempt(invoke('get_session')),
    refreshInstances(),
  ]);
  // The language lives in settings.json (the backend writes its messages in it too); the first time,
  // the system's.
  const language = settings?.settings.language ?? detectLanguage();
  await setLocale(language);
  if (!settings?.settings.language) invoke('set_language', { language }).catch(() => {});
  if (info) appInfo.set(info);
  session.set(current ?? null);
  // Not awaited: the update notice must never delay startup.
  invoke('check_launcher_update')
    .then((update) => launcherUpdate.set(update ?? null))
    .catch(() => {});
  if (accountList) accounts.set(accountList);
  if (settings) settingsView.set(settings);
  // Survives a frontend reload while a game is still running.
  if (running?.length) {
    launches.update((all) => {
      const next = { ...all };
      for (const id of running) next[id] ??= { stage: 'running', progress: null };
      return next;
    });
  }
  // A release published on the website shows up without reopening the launcher: every 30 s while the window
  // is visible and signed in, and right away when the window is focused again.
  const refreshIfSignedIn = () => {
    if (get(session) && document.visibilityState === 'visible') refreshPrivate();
  };
  setInterval(refreshIfSignedIn, 30_000);
  window.addEventListener('focus', refreshIfSignedIn);
  document.addEventListener('visibilitychange', refreshIfSignedIn);
  void checkWeb();
  window.addEventListener('online', () => checkWeb());
  window.addEventListener('offline', () => checkWeb());
  // Sign-in, sign-out and a renamed Takumi account all change the offline profile.
  let lastUser = current?.username ?? null;
  session.subscribe((value) => {
    const user = value?.username ?? null;
    if (user !== lastUser) {
      lastUser = user;
      refreshAccounts();
    }
  });
}
