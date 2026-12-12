import { beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';

const invoke = vi.fn();
vi.mock('./api.js', () => ({ invoke: (...args) => invoke(...args), listen: vi.fn(async () => () => {}) }));

const release = (version) => ({ version, notes: '', download_url: 'https://w/setup', installable: true, size: 3 });

describe('launcher updates', () => {
  let updates;
  let stores;
  let storage;
  let focus;

  beforeEach(async () => {
    vi.resetModules();
    vi.useFakeTimers();
    invoke.mockReset();
    storage = new Map();
    vi.stubGlobal('localStorage', {
      getItem: (key) => storage.get(key) ?? null,
      setItem: (key, value) => storage.set(key, value),
    });
    vi.stubGlobal('window', { addEventListener: (event, handler) => event === 'focus' && (focus = handler) });
    vi.stubGlobal('document', { visibilityState: 'visible', addEventListener: vi.fn() });
    stores = await import('./stores.js');
    updates = await import('./updates.js');
    stores.appInfo.set({ version: '0.2.0' });
  });

  const messages = () => get(stores.toasts).map((toast) => toast.message);

  it('asks when the launcher opens, and "later" keeps the notice', async () => {
    invoke.mockResolvedValue(release('0.3.0'));
    await updates.startUpdates();
    expect(get(updates.updateOpen)).toBe(true);
    updates.closeUpdate();
    expect(get(updates.updateOpen)).toBe(false);
    expect(get(updates.launcherUpdate).version).toBe('0.3.0');
  });

  it('stays quiet when up to date, offline or with a game running', async () => {
    invoke.mockResolvedValue(null);
    await updates.startUpdates();
    expect(get(updates.updateOpen)).toBe(false);
    invoke.mockRejectedValue('offline');
    await updates.startUpdates();
    expect(get(updates.updateOpen)).toBe(false);
    expect(messages()).toEqual([]);

    stores.launches.set({ id: { stage: 'running' } });
    invoke.mockResolvedValue(release('0.3.0'));
    await updates.startUpdates();
    expect(get(updates.updateOpen)).toBe(false);
    expect(get(updates.launcherUpdate).version).toBe('0.3.0');
  });

  it('looks again when the window comes back, not more than every 30 minutes', async () => {
    invoke.mockResolvedValue(null);
    await updates.startUpdates();
    invoke.mockResolvedValue(release('0.3.0'));
    await focus();
    expect(invoke).toHaveBeenCalledTimes(1);
    vi.setSystemTime(Date.now() + 31 * 60_000);
    await focus();
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(get(updates.launcherUpdate).version).toBe('0.3.0');
    // Not in the player's way: a toast, no window.
    expect(get(updates.updateOpen)).toBe(false);
    expect(messages()).toHaveLength(1);
  });

  it('cannot be closed or started twice while installing, and can be retried after a failure', async () => {
    invoke.mockResolvedValue(release('0.3.0'));
    await updates.startUpdates();
    let failInstall;
    invoke.mockImplementation(() => new Promise((_, reject) => (failInstall = reject)));
    const installing = updates.installUpdate();
    updates.installUpdate();
    updates.closeUpdate();
    expect(get(updates.updateOpen)).toBe(true);
    expect(invoke.mock.calls.filter(([command]) => command === 'install_launcher_update')).toHaveLength(1);
    failInstall('no disk');
    await installing;
    expect(get(updates.updateInstall)).toEqual({ progress: null, error: 'no disk' });
    updates.closeUpdate();
    expect(get(updates.updateOpen)).toBe(false);
  });

  it('says once that the update is done', async () => {
    invoke.mockResolvedValue(null);
    await updates.startUpdates();
    expect(messages()).toEqual([]);
    stores.appInfo.set({ version: '0.3.0' });
    await updates.startUpdates();
    await updates.startUpdates();
    expect(messages()).toHaveLength(1);
    expect(messages()[0]).toContain('0.3.0');
  });
});
