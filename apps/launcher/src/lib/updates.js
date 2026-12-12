// Launcher updates, seen from the interface (the work is in src-tauri/src/updates.rs; docs/UPDATES.md).
//
// The player is asked once when the launcher opens. A version published while it is open only shows the
// sidebar notice and a toast, so it never interrupts. No timers: it is checked again when the window comes back.
import { get, writable } from 'svelte/store';
import { invoke, listen } from './api.js';
import { tr } from './i18n.js';
import { appInfo, launches, toast } from './stores.js';

/** Newer release: `{ version, notes, download_url, installable, size }` or null. */
export const launcherUpdate = writable(null);
/** Whether the update window is open. */
export const updateOpen = writable(false);
/** The update being applied: `{ progress, error }`, or null. `progress` is null until the download starts. */
export const updateInstall = writable(null);

const RECHECK_MS = 30 * 60_000;
const VERSION_KEY = 'takumi-version';
let lastCheck = 0;

/** Resolves to the newer release or null. Rejects when the website cannot be reached. */
async function check() {
  lastCheck = Date.now();
  const update = (await invoke('check_launcher_update')) ?? null;
  // The one on screen stays put while it is being installed.
  if (!installing()) launcherUpdate.set(update);
  return update;
}

const installing = () => {
  const install = get(updateInstall);
  return Boolean(install && !install.error);
};

export function openUpdate() {
  if (!installing()) updateInstall.set(null);
  updateOpen.set(true);
}

/** "Más tarde": the sidebar notice stays and the launcher asks again the next time it opens. */
export function closeUpdate() {
  if (!installing()) updateOpen.set(false);
}

/** Ajustes → Buscar actualizaciones. */
export async function checkNow() {
  try {
    if (await check()) openUpdate();
    else toast(tr('update.upToDate'), 'success');
  } catch (error) {
    toast(error, 'error');
  }
}

/** Download and install; on success the launcher closes and opens again on the new version. */
export async function installUpdate() {
  if (installing()) return;
  updateInstall.set({ progress: null, error: null });
  try {
    await invoke('install_launcher_update');
  } catch (error) {
    updateInstall.set({ progress: null, error: String(error) });
  }
}

async function recheck() {
  if (document.visibilityState !== 'visible' || Date.now() - lastCheck < RECHECK_MS || installing()) return;
  const known = get(launcherUpdate)?.version;
  const update = await check().catch(() => null);
  if (update && update.version !== known) toast(tr('update.found', { version: update.version }));
}

/** Once per version: tell the player the update they accepted is done. */
function announceUpdated(version) {
  try {
    const previous = localStorage.getItem(VERSION_KEY);
    localStorage.setItem(VERSION_KEY, version);
    if (previous && previous !== version) toast(tr('update.done', { version }), 'success');
  } catch {
    // Storage unavailable: only the message is lost.
  }
}

/** Called once the interface is ready; never delays it. */
export async function startUpdates() {
  const version = get(appInfo)?.version;
  if (version) announceUpdated(version);
  window.addEventListener('focus', recheck);
  document.addEventListener('visibilitychange', recheck);
  await listen('update-progress', (progress) =>
    updateInstall.update((install) => install && { ...install, progress }),
  );
  const update = await check().catch(() => null);
  // A game started in the meantime matters more: the sidebar notice is enough.
  if (update && !Object.keys(get(launches)).length) openUpdate();
}
