import { describe, expect, it } from 'vitest';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import es from '../locales/es.json';
import en from '../locales/en.json';
import { translate } from './i18n.js';

const src = join(dirname(fileURLToPath(import.meta.url)), '..');

/** "a.b.c" -> value for every leaf; plural objects ({ one, other }) count as one leaf. */
function leaves(node, prefix = '', out = {}) {
  for (const [key, value] of Object.entries(node)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof value === 'object' && !('other' in value)) leaves(value, path, out);
    else out[path] = value;
  }
  return out;
}

const placeholders = (value) =>
  [...JSON.stringify(value).matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

function sources(dir = src, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      if (name !== 'locales') sources(path, out);
    } else if (/\.(svelte|js)$/.test(name) && !/\.test\.js$/.test(name) && name !== 'i18n.js') {
      out.push({ path, text: readFileSync(path, 'utf8') });
    }
  }
  return out;
}

describe('dictionaries', () => {
  const esKeys = leaves(es);
  const enKeys = leaves(en);

  it('have the same keys', () => {
    expect(Object.keys(enKeys).sort()).toEqual(Object.keys(esKeys).sort());
  });

  it('use the same placeholders', () => {
    for (const key of Object.keys(esKeys)) {
      expect(placeholders(enKeys[key]), key).toBe(placeholders(esKeys[key]));
    }
  });

  it('cover every key the interface uses', () => {
    const used = new Set();
    const prefixes = new Set();
    for (const { text } of sources()) {
      for (const m of text.matchAll(/(?:\$t|\btr)\(\s*'([\w.]+)'/g)) used.add(m[1]);
      // Keys built at run time: `stage.${x}` -> the "stage" group must exist.
      for (const m of text.matchAll(/(?:\$t|\btr)\(\s*`([\w.]+)\.\$\{/g)) prefixes.add(m[1]);
    }
    expect(used.size).toBeGreaterThan(100);
    const missing = [...used].filter((key) => !(key in esKeys));
    expect(missing).toEqual([]);
    for (const prefix of prefixes) {
      expect(Object.keys(esKeys).some((k) => k.startsWith(`${prefix}.`)), prefix).toBe(true);
    }
  });
});

describe('translate', () => {
  const spanish = { id: 'es', dictionary: es };
  const english = { id: 'en', dictionary: en };

  it('fills placeholders', () => {
    expect(translate(english, 'app.newVersion', { version: '1.2' })).toBe('New version 1.2');
  });

  it('picks the plural form', () => {
    expect(translate(spanish, 'settings.cores', { count: 1 })).toBe('1 núcleo');
    expect(translate(spanish, 'settings.cores', { count: 16 })).toBe('16 núcleos');
    expect(translate(english, 'content.files', { count: 2 })).toBe('2 files');
  });

  it('falls back to Spanish, then to the key', () => {
    expect(translate({ id: 'en', dictionary: {} }, 'nav.news')).toBe('Noticias');
    expect(translate(english, 'does.not.exist')).toBe('does.not.exist');
  });
});

describe('interface files', () => {
  it('have no Spanish text outside the dictionaries', () => {
    const offenders = [];
    for (const { path, text } of sources()) {
      const markup = text.replace(/<style[\s\S]*?<\/style>/g, '');
      markup.split('\n').forEach((line, index) => {
        const code = line.trim();
        if (/^(\/\/|\*|\/\*|<!--)/.test(code)) return; // comments
        if (/[áéíóúñ¿¡]/i.test(code.replace(/\/\/.*$/, ''))) offenders.push(`${path}:${index + 1}`);
      });
    }
    expect(offenders).toEqual([]);
  });
});
