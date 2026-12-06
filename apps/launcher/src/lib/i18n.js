// Interface languages. Deliberately tiny (no library): a store with the active dictionary, `{name}`
// placeholders and plurals through the built-in Intl.PluralRules.
//
// Spanish is bundled (default and fallback); every other language is a separate chunk loaded only when
// chosen. Adding one = a JSON file in ../locales + an entry in LANGUAGES + a loader below.
import { derived, get, writable } from 'svelte/store';
import es from '../locales/es.json';

export const LANGUAGES = [
  { id: 'es', name: 'Español' },
  { id: 'en', name: 'English' },
];

const loaders = {
  en: () => import('../locales/en.json'),
};
const loaded = { es };
const KEY = 'takumi-language';

const current = writable({ id: 'es', dictionary: es });

/** Active language id ("es", "en"…). */
export const locale = derived(current, ($current) => $current.id);

/** Language of the system (WebView2 takes it from Windows), or the one last used on this device. */
export function detectLanguage() {
  try {
    const saved = localStorage.getItem(KEY);
    if (LANGUAGES.some((l) => l.id === saved)) return saved;
  } catch {
    // Storage unavailable: fall back to the system language.
  }
  const system = (navigator.language || '').toLowerCase();
  return LANGUAGES.find((l) => system.startsWith(l.id))?.id ?? 'en';
}

export async function setLocale(id) {
  if (!LANGUAGES.some((l) => l.id === id)) id = 'es';
  loaded[id] ??= (await loaders[id]()).default;
  current.set({ id, dictionary: loaded[id] });
  document.documentElement.lang = id;
  try {
    localStorage.setItem(KEY, id);
  } catch {
    // Optional: only speeds up the next start.
  }
}

function lookup(dictionary, key) {
  return key.split('.').reduce((node, part) => node?.[part], dictionary);
}

export function translate({ id, dictionary }, key, params) {
  let value = lookup(dictionary, key) ?? lookup(es, key);
  if (value && typeof value === 'object' && params?.count != null) {
    value = value[new Intl.PluralRules(id).select(params.count)] ?? value.other;
  }
  if (typeof value !== 'string') {
    if (import.meta.env?.DEV) console.warn(`i18n: falta «${key}»`);
    return key;
  }
  return params ? value.replace(/\{(\w+)\}/g, (match, name) => params[name] ?? match) : value;
}

/** In components: `$t('nav.instances')`, `$t('toast.saved', { name })`. */
export const t = derived(current, ($current) => (key, params) => translate($current, key, params));

/** Outside components (stores, helpers): the text in the language active right now. */
export function tr(key, params) {
  return translate(get(current), key, params);
}
