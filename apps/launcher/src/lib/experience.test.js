import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';

describe('appearance preferences', () => {
  let system;
  let storage;
  let cleanup;
  let changeTheme;

  beforeEach(() => {
    vi.resetModules();
    system = {
      matches: false,
      addEventListener: vi.fn((event, handler) => {
        changeTheme = handler;
      }),
      removeEventListener: vi.fn(),
    };
    storage = { getItem: vi.fn(() => null), setItem: vi.fn() };
    vi.stubGlobal('localStorage', storage);
    vi.stubGlobal('window', { matchMedia: vi.fn(() => system) });
    vi.stubGlobal('document', {
      documentElement: { dataset: {} },
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });
  });

  afterEach(() => {
    cleanup?.();
    cleanup = undefined;
    vi.unstubAllGlobals();
  });

  it('uses the system theme before mounting the UI', async () => {
    system.matches = true;
    const { experience } = await import('./experience.js');
    expect(get(experience).theme).toBe('system');
    expect(document.documentElement.dataset.theme).toBe('dark');
  });

  it('restores a saved theme and existing sound preferences before mounting', async () => {
    storage.getItem.mockReturnValue(JSON.stringify({ theme: 'light', sound: false, volume: 20 }));
    system.matches = true;
    const { experience } = await import('./experience.js');
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(get(experience)).toMatchObject({ theme: 'light', sound: false, volume: 20 });
  });

  it('follows system changes only while Sistema is selected', async () => {
    const { experience, mountExperience } = await import('./experience.js');
    cleanup = mountExperience();
    system.matches = true;
    changeTheme();
    expect(document.documentElement.dataset.theme).toBe('dark');
    experience.update((value) => ({ ...value, theme: 'light' }));
    changeTheme();
    expect(document.documentElement.dataset.theme).toBe('light');
    experience.update((value) => ({ ...value, theme: 'system' }));
    expect(document.documentElement.dataset.theme).toBe('dark');
    system.matches = false;
    changeTheme();
    expect(document.documentElement.dataset.theme).toBe('light');
  });

  it('persists changes immediately and removes system listeners on teardown', async () => {
    const { experience, mountExperience } = await import('./experience.js');
    cleanup = mountExperience();
    experience.update((value) => ({ ...value, theme: 'dark' }));
    expect(JSON.parse(storage.setItem.mock.calls.at(-1)[1]).theme).toBe('dark');
    cleanup();
    cleanup = undefined;
    expect(system.removeEventListener).toHaveBeenCalledWith('change', changeTheme);
  });

  it.each(['{invalid', JSON.stringify({ theme: 'unknown' })])(
    'recovers from invalid preferences: %s',
    async (saved) => {
      storage.getItem.mockReturnValue(saved);
      const { experience } = await import('./experience.js');
      expect(get(experience).theme).toBe('system');
      expect(document.documentElement.dataset.theme).toBe('light');
    },
  );

  it('keeps theme controls working when storage is blocked', async () => {
    storage.getItem.mockImplementation(() => {
      throw new Error('Storage blocked');
    });
    storage.setItem.mockImplementation(() => {
      throw new Error('Storage blocked');
    });
    const { experience, mountExperience } = await import('./experience.js');
    cleanup = mountExperience();
    experience.update((value) => ({ ...value, theme: 'dark' }));
    expect(document.documentElement.dataset.theme).toBe('dark');
  });
});
