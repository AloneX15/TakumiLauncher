import { get } from 'svelte/store';
import { locale, tr } from './i18n.js';

const UNITS = [
  ['year', 365 * 24 * 3600],
  ['month', 30 * 24 * 3600],
  ['day', 24 * 3600],
  ['hour', 3600],
  ['minute', 60],
];

// Formatters follow the interface language; rebuilt only when it changes.
let formatsFor = null;
let formats = null;
function intl() {
  const id = get(locale);
  if (formatsFor !== id) {
    formatsFor = id;
    formats = {
      relative: new Intl.RelativeTimeFormat(id, { numeric: 'auto' }),
      compact: new Intl.NumberFormat(id, { notation: 'compact', maximumFractionDigits: 1 }),
    };
  }
  return formats;
}

/** "hace 3 horas", "ayer"… */
export function timeAgo(iso) {
  const seconds = (new Date(iso).getTime() - Date.now()) / 1000;
  for (const [unit, size] of UNITS) {
    if (Math.abs(seconds) >= size) return intl().relative.format(Math.round(seconds / size), unit);
  }
  return tr('format.justNow');
}

export function megabytes(bytes) {
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(mb < 10 ? 1 : 0)} MB`;
}

/** 1234567 -> "1,2 M" */
export function compactNumber(value) {
  return intl().compact.format(value);
}

/** Forge lists versions as "<minecraft>-<build>"; show only the build. */
export function loaderVersionLabel(version, minecraft) {
  return version.startsWith(`${minecraft}-`) ? version.slice(minecraft.length + 1) : version;
}

/**
 * Text after a loader version in the version selector. `stable` comes from the loader's own metadata: for Fabric,
 * Quilt and NeoForge a version that is not stable is a beta; Forge only marks one build as the recommended one, so
 * the rest are not betas and only the recommended one is tagged.
 */
export function loaderVersionTag(loader, stable) {
  if (loader === 'forge') return stable ? ` (${tr('format.recommended')})` : '';
  return stable ? '' : ' (beta)';
}

/** Text of the checkbox that adds the not-stable versions to the list (Forge calls them "not recommended"). */
export function loaderBetaToggleLabel(loader) {
  return tr(loader === 'forge' ? 'format.showNotRecommended' : 'format.showBetas');
}

const LOADER_NAMES = {
  vanilla: 'Vanilla',
  fabric: 'Fabric',
  quilt: 'Quilt',
  forge: 'Forge',
  neoforge: 'NeoForge',
};

export function loaderName(loader) {
  return LOADER_NAMES[loader] ?? loader;
}

const STAGES = ['auth', 'metadata', 'repair', 'sync', 'downloading', 'java', 'loader', 'natives', 'starting', 'running'];

/** Label and 0–1 fraction (null when indeterminate) for a launch state. */
export function describeLaunch(launch) {
  const label = STAGES.includes(launch.stage) ? tr(`stage.${launch.stage}`) : launch.stage;
  const p = launch.progress;
  if (!p || p.files_total === 0) return { label, fraction: null };

  const byBytes = p.bytes_total > 0;
  const fraction = byBytes ? p.bytes_done / p.bytes_total : p.files_done / p.files_total;
  const detail = byBytes
    ? `${megabytes(p.bytes_done)} / ${megabytes(p.bytes_total)}`
    : `${p.files_done} / ${p.files_total}`;
  return { label: `${label} · ${detail}`, fraction: Math.min(1, Math.max(0, fraction)) };
}
