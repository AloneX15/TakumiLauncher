// Thin wrapper over the Tauri global (enabled by `withGlobalTauri`), so the
// UI can also be opened in a plain browser during development.
import { tr } from './i18n.js';

const tauri = window.__TAURI__;

export const isTauri = Boolean(tauri);

export function invoke(command, args) {
  if (!tauri) return Promise.reject(tr('app.needsDesktop') + ' cargo tauri dev.');
  return tauri.tauri.invoke(command, args);
}

/** Subscribe to a backend event; resolves to an unsubscribe function. */
export function listen(event, handler) {
  if (!tauri) return Promise.resolve(() => {});
  return tauri.event.listen(event, (e) => handler(e.payload));
}

/** Native "open file" dialog; resolves to the chosen path or null. */
export async function pickFile(name, extensions) {
  if (!tauri) return null;
  const path = await tauri.dialog.open({ multiple: false, filters: [{ name, extensions }] });
  return typeof path === 'string' ? path : null;
}

/**
 * Files dragged over the window: `handler({ type: 'hover' | 'drop' | 'cancel', paths })`. Resolves to an
 * unsubscribe function. (The webview's own drag events never see files: Tauri handles them.)
 */
export function onFileDrop(handler) {
  if (!tauri?.window) return Promise.resolve(() => {});
  return tauri.window.appWindow.onFileDropEvent((e) => handler(e.payload));
}

export function openExternal(url) {
  return tauri ? tauri.shell.open(url) : window.open(url, '_blank');
}
