<script>
  // Asks to update the launcher, then shows the download. See lib/updates.js.
  import Modal from './Modal.svelte';
  import { openExternal } from '../lib/api.js';
  import { megabytes } from '../lib/format.js';
  import { t } from '../lib/i18n.js';
  import { appInfo, launches } from '../lib/stores.js';
  import { closeUpdate, installUpdate, launcherUpdate, updateInstall } from '../lib/updates.js';

  $: update = $launcherUpdate;
  $: working = Boolean($updateInstall && !$updateInstall.error);
  $: progress = $updateInstall?.progress;
  $: percent = progress?.bytes_total
    ? Math.min(100, Math.round((progress.bytes_done / progress.bytes_total) * 100))
    : 0;
  // `files_total` is 0 when the installer was already downloaded.
  $: downloaded = Boolean(progress && progress.files_done >= progress.files_total);
  $: busy = Object.keys($launches).length > 0;

  function download() {
    openExternal(update.download_url);
    closeUpdate();
  }
</script>

<Modal title={$t('update.title')} closable={!working} on:close={closeUpdate}>
  <p class="versions">
    <span class="muted">v{$appInfo?.version}</span>
    <span class="muted" aria-hidden="true">→</span>
    <strong>v{update.version}</strong>
    {#if update.size}<span class="muted small">{megabytes(update.size)}</span>{/if}
  </p>

  {#if update.notes}
    <h3>{$t('update.notes')}</h3>
    <div class="notes selectable">{update.notes.trim()}</div>
  {/if}

  <div aria-live="polite">
    {#if working}
      <div class="status">
        <span>{downloaded ? $t('update.installing') : $t('update.downloading')}</span>
        {#if !downloaded}<span class="muted">{percent}%</span>{/if}
      </div>
      <progress max="100" value={downloaded ? 100 : percent} aria-label={$t('update.downloading')}></progress>
      <p class="muted small">{$t('update.restarts')}</p>
    {:else if $updateInstall?.error}
      <p class="error">{$updateInstall.error}</p>
      <p class="muted small">{$t('update.failedHelp')}</p>
    {:else if !update.installable}
      <p class="muted small">{$t('update.manualHelp')}</p>
    {:else if busy}
      <p class="warning">{$t('update.closeGame')}</p>
    {:else}
      <p class="muted small">{$t('update.help')}</p>
    {/if}
  </div>

  <svelte:fragment slot="footer">
    <div class="spacer" />
    {#if !working}
      <button class="ghost" data-sound="off" on:click={closeUpdate}>{$t('update.later')}</button>
      {#if !update.installable}
        <button class="primary" on:click={download}>{$t('update.download')}</button>
      {:else}
        {#if $updateInstall?.error}
          <button on:click={download}>{$t('update.download')}</button>
        {/if}
        <button class="primary" disabled={busy} on:click={installUpdate}>
          {$updateInstall?.error ? $t('common.retry') : $t('update.now')}
        </button>
      {/if}
    {/if}
  </svelte:fragment>
</Modal>

<style>
  .versions {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 16px;
    margin-bottom: 14px;
  }

  h3 {
    margin: 0 0 6px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .notes {
    white-space: pre-line;
    overflow-wrap: anywhere;
    max-height: 220px;
    overflow-y: auto;
    padding: 12px 14px;
    margin-bottom: 14px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  .status {
    display: flex;
    justify-content: space-between;
    margin-bottom: 8px;
  }

  progress {
    appearance: none;
    display: block;
    width: 100%;
    height: 8px;
    margin-bottom: 10px;
    border: 0;
    border-radius: 999px;
    overflow: hidden;
    background: var(--surface-3);
  }

  progress::-webkit-progress-bar {
    background: var(--surface-3);
  }

  progress::-webkit-progress-value {
    background: var(--accent);
    border-radius: 999px;
    transition: width 180ms ease;
  }

  .error {
    color: var(--danger);
    margin-bottom: 6px;
  }

  .warning {
    color: var(--warning);
  }
</style>
