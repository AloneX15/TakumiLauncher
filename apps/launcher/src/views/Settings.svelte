<script>
  import { invoke } from '../lib/api.js';
  import { appInfo, attempt, settingsView, toast } from '../lib/stores.js';
  import { experience } from '../lib/experience.js';
  import { locale, t } from '../lib/i18n.js';
  import ThemeSelector from '../components/ThemeSelector.svelte';
  import LanguageSelector from '../components/LanguageSelector.svelte';
  import LegalNotice from '../components/LegalNotice.svelte';
  import { checkNow } from '../lib/updates.js';

  // Edit a copy; the store only changes once the backend has saved it.
  let draft = { ...$settingsView.settings, java_path: $settingsView.settings.java_path ?? '' };
  let saving = false;

  // Read when Ajustes opens (a few system queries); nothing is kept once the view closes.
  let system = null;
  invoke('get_system_profile')
    .then((value) => (system = value))
    .catch(() => {});
  $: mainGpu =
    system?.profile.gpus.find((gpu) => !gpu.integrated) ?? system?.profile.gpus[0] ?? null;
  // Up to the installed RAM, and never below what is already chosen.
  $: sliderMax = Math.max(
    draft.memory_mb,
    system ? Math.floor(system.profile.total_ram_mb / 512) * 512 : 16384,
  );

  /** Windows reports 15.8 GB for 16 GB installed. */
  const roundGb = (mb) => Math.round(mb / 1024) * 1024;
  $: gbFormat = new Intl.NumberFormat($locale, { maximumFractionDigits: 1 });
  $: gb = (mb) => `${gbFormat.format(Math.round((mb / 1024) * 10) / 10)} GB`;

  // The language is saved on its own the moment it changes, so it never makes the form dirty.
  $: dirty =
    JSON.stringify(normalise(draft)) !==
    JSON.stringify({ ...$settingsView.settings, language: null });

  function normalise(value) {
    return {
      ...value,
      memory_mb: Number(value.memory_mb) || 0,
      java_path: value.java_path.trim() || null,
      language: null,
    };
  }

  async function save() {
    saving = true;
    const saved = await attempt(invoke('save_settings', { settings: normalise(draft) }));
    saving = false;
    if (saved) {
      settingsView.set(saved);
      draft = { ...saved.settings, java_path: saved.settings.java_path ?? '' };
      toast($t('settings.saved'), 'success');
    }
  }

  let checking = false;
  async function checkUpdates() {
    checking = true;
    await checkNow();
    checking = false;
  }
</script>

<header>
  <h1>{$t('nav.settings')}</h1>
  <p class="muted">{$t('settings.intro')}</p>
</header>

<!-- Launcher preferences: applied and saved the moment they change. -->
<div class="group-head">
  <div>
    <div class="eyebrow">{$t('settings.groupLauncher')}</div>
    <p class="muted small">{$t('settings.groupLauncherHelp')}</p>
  </div>
</div>

<section class="card">
  <h2>{$t('app.appearance')}</h2>
  <p class="muted help">{$t('settings.appearanceHelp')}</p>
  <ThemeSelector />
  <label class="row check motion">
    <input type="checkbox" bind:checked={$experience.reducedMotion} />
    <span>
      {$t('settings.reduceMotion')}
      <span class="muted small">· {$t('settings.reduceMotionHelp')}</span>
    </span>
  </label>
</section>

<section class="card">
  <h2>{$t('language.label')}</h2>
  <p class="muted help">{$t('settings.languageHelp')}</p>
  <div class="language-field"><LanguageSelector /></div>
</section>

<section class="card">
  <h2>{$t('settings.sound')}</h2>
  <label class="row check preference">
    <input type="checkbox" bind:checked={$experience.sound} />
    <span>{$t('settings.sounds')}</span>
  </label>
  <label class="field">
    <span>{$t('settings.volume', { volume: $experience.volume })}</span>
    <input
      aria-label={$t('settings.volumeLabel')}
      type="range"
      min="0"
      max="100"
      step="5"
      disabled={!$experience.sound}
      bind:value={$experience.volume}
    />
  </label>
</section>

{#if $appInfo}
  <section class="card">
    <h2>{$t('settings.data')}</h2>
    <div class="row">
      <code class="selectable path">{$appInfo.data_dir}</code>
      <div class="spacer" />
      <button on:click={() => attempt(invoke('open_data_folder'))}>{$t('settings.openFolder')}</button>
    </div>
  </section>
{/if}

<!-- Game defaults: saved together with the button. -->
<div class="group-head game">
  <div>
    <div class="eyebrow">{$t('settings.groupGame')}</div>
    <p class="muted small">{$t('settings.groupGameHelp')}</p>
  </div>
  <div class="spacer" />
  <button class="primary" disabled={!dirty || saving} on:click={save}>{$t('settings.save')}</button>
</div>

<section class="card">
  <h2>{$t('settings.performance')}</h2>

  {#if system}
    <p class="muted small pc">
      {$t('settings.yourPc')}: {[
        $t('settings.ram', { size: gb(roundGb(system.profile.total_ram_mb)) }),
        $t('settings.cores', { count: system.profile.logical_cpus }),
        mainGpu?.name,
      ]
        .filter(Boolean)
        .join(' · ')}
    </p>
  {/if}

  <div class="field">
    <span>{$t('settings.memory')}</span>
    <div class="segmented" role="radiogroup" aria-label={$t('settings.memory')}>
      <label class:selected={draft.memory_mode === 'auto'}>
        <input type="radio" bind:group={draft.memory_mode} value="auto" />{$t('settings.memoryAuto')}
      </label>
      <label class:selected={draft.memory_mode === 'manual'}>
        <input type="radio" bind:group={draft.memory_mode} value="manual" />{$t(
          'settings.memoryManual',
        )}
      </label>
    </div>
  </div>
  {#if draft.memory_mode === 'auto'}
    <p class="muted small mode-note">
      {system
        ? $t('settings.memoryAutoHelpPc', {
            vanilla: gb(system.vanilla_mb),
            max: gb(system.ceiling_mb),
          })
        : $t('settings.memoryAutoHelp')}
    </p>
  {:else}
    <label class="field">
      <span>{$t('settings.maxMemory', { size: gb(draft.memory_mb) })}</span>
      <input type="range" min="1024" max={sliderMax} step="512" bind:value={draft.memory_mb} />
    </label>
    {#if system && draft.memory_mb > system.ceiling_mb}
      <p class="small warning">{$t('settings.tooMuchMemory', { max: gb(system.ceiling_mb) })}</p>
    {/if}
  {/if}

  {#if system?.profile.hybrid_graphics}
    <label class="row check">
      <input type="checkbox" bind:checked={draft.prefer_dedicated_gpu} />
      <span>
        {$t('settings.dedicatedGpu')}
        <span class="muted small">
          — {$t('settings.dedicatedGpuHelp', { gpu: mainGpu?.name ?? '' })}
        </span>
      </span>
    </label>
  {/if}

  <label class="field">
    <span>{$t('settings.javaPath')}</span>
    <input bind:value={draft.java_path} placeholder={$t('settings.automatic')} spellcheck="false" />
  </label>

  <label class="field">
    <span>{$t('settings.jvmArgs')}</span>
    <input bind:value={draft.jvm_args} placeholder="-XX:+UseG1GC" spellcheck="false" />
  </label>

  <label class="row check">
    <input type="checkbox" bind:checked={draft.optimize_game} />
    <span>
      {$t('settings.optimizeGame')}
      <span class="muted small">— {$t('settings.optimizeGameHelp')}</span>
    </span>
  </label>

  <label class="row check">
    <input type="checkbox" bind:checked={draft.minimize_on_launch} />
    <span>
      {$t('settings.minimizeOnLaunch')}
      <span class="muted small">— {$t('settings.minimizeOnLaunchHelp')}</span>
    </span>
  </label>
</section>

<section class="card">
  <h2>{$t('settings.versions')}</h2>
  <label class="row check">
    <input type="checkbox" bind:checked={draft.show_snapshots} />
    <span>{$t('settings.showSnapshots')}</span>
  </label>
</section>

<section class="card about">
  <h2>{$t('legal.about')}</h2>
  <div class="small"><LegalNotice /></div>
  {#if $appInfo}
    <div class="row version">
      <span class="muted small">Takumi Launcher v{$appInfo.version}</span>
      <div class="spacer" />
      <button disabled={checking} on:click={checkUpdates}>
        {checking ? $t('update.checking') : $t('update.check')}
      </button>
    </div>
  {/if}
</section>

<style>
  header {
    margin-bottom: 22px;
  }

  section {
    margin-bottom: 16px;
    max-width: 720px;
  }

  section :global(label.field:last-child) {
    margin-bottom: 0;
  }

  .check {
    cursor: pointer;
  }

  .about .version {
    margin: 12px 0 0;
  }
  .preference {
    margin-bottom: 18px;
  }

  .help {
    margin-bottom: 14px;
  }
  .motion {
    margin-top: 16px;
  }
  .language-field {
    max-width: 260px;
  }

  /* Two groups: launcher preferences (instant) and game defaults (saved with the button). */
  .group-head {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 10px 16px;
    max-width: 720px;
    margin: 0 0 12px;
  }
  .group-head.game {
    margin-top: 30px;
  }
  .group-head p {
    margin: 0;
  }
  .eyebrow {
    color: var(--muted);
    font-size: 10px;
    letter-spacing: 0.16em;
    font-weight: 650;
    margin-bottom: 5px;
  }
  /* Long labels wrap their text, never the checkbox onto its own line. */
  .check {
    align-items: flex-start;
    flex-wrap: nowrap;
  }
  .check input {
    flex-shrink: 0;
    margin-top: 4px;
  }
  section > .row:not(.check) {
    flex-wrap: wrap;
  }

  .pc {
    margin: -4px 0 14px;
  }
  .mode-note {
    margin: -6px 0 16px;
  }
  .warning {
    margin: -6px 0 16px;
    color: var(--danger);
  }
  .segmented {
    display: flex;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    width: fit-content;
    max-width: 100%;
    flex-wrap: wrap;
  }
  .segmented label {
    padding: 7px 12px;
    border-radius: calc(var(--radius) - 2px);
    cursor: pointer;
    color: var(--muted);
  }
  .segmented label.selected {
    background: var(--accent-soft);
    color: var(--text);
  }
  .segmented input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .segmented label:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .path {
    font-size: 12.5px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
</style>
