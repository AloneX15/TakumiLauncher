<script>
  import { createEventDispatcher, onDestroy, onMount } from 'svelte';
  import { invoke, listen, pickFile } from '../lib/api.js';
  import { compactNumber, megabytes } from '../lib/format.js';
  import { attempt, refreshInstances, toast } from '../lib/stores.js';
  import Modal from './Modal.svelte';
  import { t } from '../lib/i18n.js';

  const dispatch = createEventDispatcher();

  let query = '';
  let results = null;
  /** Title of the pack being installed, or null. */
  let installing = null;
  let progress = null;
  let unlisten = () => {};

  $: scheduleSearch(query);
  $: fraction =
    progress && progress.bytes_total > 0 ? progress.bytes_done / progress.bytes_total : null;

  onMount(async () => {
    unlisten = await listen('modpack-progress', (p) => (progress = p));
  });
  onDestroy(() => unlisten());

  let timer;
  let request = 0;
  function scheduleSearch(current) {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      const id = ++request;
      const page = await attempt(invoke('search_modpacks', { query: current, offset: 0 }));
      if (id === request && page) results = page;
    }, 300);
  }

  async function run(title, command, args) {
    installing = title;
    progress = null;
    try {
      const instance = await invoke(command, args);
      await refreshInstances();
      toast($t('instanceSettings.duplicated', { name: instance.name }), 'success');
      dispatch('close');
    } catch (error) {
      toast(error, 'error');
      installing = null;
    }
  }

  async function fromFile() {
    const path = await pickFile($t('modpack.file'), ['mrpack']);
    if (path) run(path.split(/[\\/]/).pop(), 'import_modpack', { path });
  }

  // Closing mid-install would hide the only progress indicator.
  const close = () => !installing && dispatch('close');
</script>

<Modal title={$t('instances.installModpack')} on:close={close}>
  {#if installing}
    <div class="progress">
      <p>{$t('modpack.installing')} <strong>{installing}</strong>…</p>
      <div class="bar" class:indeterminate={fraction === null}>
        <div class="fill" style:width={`${(fraction ?? 0) * 100}%`} />
      </div>
      <p class="muted small">
        {#if progress && progress.files_total > 0}
          {$t('modpack.files', { done: progress.files_done, total: progress.files_total })}
          {#if progress.bytes_total > 0}· {megabytes(progress.bytes_done)} / {megabytes(
              progress.bytes_total,
            )}{/if}
        {:else}
          {$t('stage.metadata')}
        {/if}
      </p>
    </div>
  {:else}
    <div class="row top">
      <input
        aria-label={$t('modpack.search')}
        bind:value={query}
        placeholder={`${$t('modpack.search')}…`}
        spellcheck="false"
      />
      <button on:click={fromFile}>{$t('modpack.fromFile')}</button>
    </div>
    <div class="results">
      {#if results}
        {#each results.hits as hit (hit.project_id)}
          <div class="hit">
            {#if hit.icon_url}
              <img src={hit.icon_url} alt="" loading="lazy" />
            {:else}
              <div class="placeholder">{hit.title[0].toUpperCase()}</div>
            {/if}
            <div class="text">
              <div class="title">{hit.title}</div>
              <div class="muted small clamp">{hit.description}</div>
              <div class="muted small">{$t('content.downloads', { count: hit.downloads, n: compactNumber(hit.downloads) })}</div>
            </div>
            <button
              class="primary"
              on:click={() => run(hit.title, 'install_modpack', { project: hit.project_id })}
            >
              {$t('content.install')}
            </button>
          </div>
        {:else}
          <p class="muted">{$t('modpack.noResults')}</p>
        {/each}
      {:else}
        <p class="muted">{$t('content.searching')}</p>
      {/if}
    </div>
    <p class="muted small note">{$t('modpack.note')}</p>
  {/if}
</Modal>

<style>
  .top {
    margin-bottom: 12px;
  }

  .top button {
    white-space: nowrap;
  }

  .results {
    display: flex;
    flex-direction: column;
    gap: 4px;
    height: clamp(140px, 42dvh, 340px);
    overflow-y: auto;
    margin: 0 -6px;
    padding: 0 6px;
  }

  .hit {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 4px;
    border-bottom: 1px solid var(--border);
  }

  img,
  .placeholder {
    width: 46px;
    height: 46px;
    border-radius: 9px;
    flex-shrink: 0;
    object-fit: cover;
    background: var(--surface-3);
  }

  .placeholder {
    display: grid;
    place-items: center;
    font-weight: 700;
    color: var(--muted);
  }

  .text {
    flex: 1;
    min-width: 0;
  }

  .title {
    font-weight: 600;
  }

  .clamp {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .note {
    margin-top: 12px;
  }

  .progress {
    padding: 28px 0 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .bar {
    height: 8px;
    border-radius: 4px;
    background: var(--surface-3);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    background: var(--accent);
    border-radius: 4px;
    transition: width 0.2s;
  }

  .indeterminate .fill {
    width: 35% !important;
    animation: slide 1.1s ease-in-out infinite;
  }
  @media (max-width: 480px) {
    .top {
      flex-wrap: wrap;
    }
    .top > button {
      width: 100%;
    }
    .hit {
      flex-wrap: wrap;
      gap: 10px;
    }
    .text {
      flex-basis: calc(100% - 60px);
    }
    .hit > button {
      width: 100%;
    }
  }

  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(290%);
    }
  }
</style>
