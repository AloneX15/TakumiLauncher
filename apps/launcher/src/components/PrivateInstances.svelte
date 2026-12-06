<script>
  import { createEventDispatcher } from 'svelte';
  import { invoke, openExternal } from '../lib/api.js';
  import { describeLaunch, loaderName } from '../lib/format.js';
  import {
    accounts,
    appInfo,
    attempt,
    instances,
    launch,
    launches,
    privateInstances,
    privateUpdates,
    refreshInstances,
    restartPrivate,
    stop,
    syncPrivate,
    toast,
  } from '../lib/stores.js';
  import Modal from './Modal.svelte';
  import InstanceSettingsModal from './InstanceSettingsModal.svelte';
  import { t } from '../lib/i18n.js';

  const dispatch = createEventDispatcher();

  let joining = false;
  let link = '';
  let sending = false;
  let editing = null;

  $: remote = $privateInstances.list ?? [];
  $: remoteIds = new Set(remote.map((r) => r.id));
  // Downloaded before, but the user is no longer a member (or it was deleted).
  $: orphans = $instances.filter(
    (i) => i.managed && !remoteIds.has(i.id) && $privateInstances.list,
  );
  $: local = (id) => $instances.find((i) => i.id === id);

  // Cover images the organizer uploaded on the website, by `id:sha` (a new image has a new key).
  let covers = {};
  const requested = new Set();
  $: loadCovers(remote);
  const coverKey = (item) => `${item.id}:${item.image}`;

  function loadCovers(list) {
    for (const item of list) {
      if (!item.image) continue;
      const key = coverKey(item);
      if (requested.has(key)) continue;
      requested.add(key);
      invoke('private_instance_image', { id: item.id, sha: item.image })
        .then((url) => (covers = { ...covers, [key]: url }))
        .catch(() => requested.delete(key)); // try again on the next refresh
    }
  }

  function play(item) {
    if (!$accounts.active) {
      toast($t('instances.addAccountFirst'), 'error');
      dispatch('accounts');
      return;
    }
    launch(item.id);
  }

  async function join() {
    sending = true;
    try {
      await invoke('join_private_instance', { link });
      toast($t('private.joined'), 'success');
      joining = false;
      link = '';
      await refreshInstances();
    } catch (error) {
      toast(error, 'error');
    } finally {
      sending = false;
    }
  }

  async function forget(instance) {
    const done = await attempt(invoke('delete_instance', { id: instance.id }).then(() => true));
    if (done) refreshInstances();
  }
</script>

<section class="private">
  <div class="row head">
    <div>
      <div class="eyebrow">{$t('private.eyebrow')}</div>
      <h2>{$t('private.title')}</h2>
    </div>
    <div class="spacer" />
    {#if $appInfo}
      <button class="ghost" on:click={() => openExternal(`${$appInfo.web_url}/instancias`)}>
        {$t('private.manageWeb')}
      </button>
    {/if}
    <button on:click={() => (joining = true)}>{$t('private.joinLink')}</button>
  </div>

  {#if $privateInstances.error && !$privateInstances.list}
    <p class="muted small">{$t('private.loadFailed', { error: $privateInstances.error })}</p>
  {:else if $privateInstances.list && remote.length === 0 && orphans.length === 0}
    <p class="muted small">{$t('private.none')}</p>
  {/if}

  {#if remote.length || orphans.length}
    <div class="list">
      {#each remote as item (item.id)}
        {@const state = $launches[item.id]}
        {@const progress = state && describeLaunch(state)}
        {@const installed = local(item.id)}
        {@const cover = item.image && covers[coverKey(item)]}
        <article class="card item" class:active={state} class:with-cover={cover}>
          {#if cover}
            <img class="cover" src={cover} alt="" />
          {/if}
          <div class="info">
            <div class="title" title={item.name}>{item.name}</div>
            <div class="row tags">
              <span class="badge">{item.minecraft}</span>
              {#if item.loader !== 'vanilla'}<span class="badge accent">
                  {loaderName(item.loader)}
                </span>{/if}
              {#if item.version === 0}
                <span class="badge">{$t('private.unpublished')}</span>
              {:else if !item.installed_version}
                <span class="badge">{$t('private.notDownloaded')}</span>
              {:else if item.update_required}
                <span class="badge warning">{$t('private.mandatory')}</span>
              {:else}
                <span class="badge success">v{item.version}</span>
              {/if}
              {#if item.server}<span class="muted small">{item.server}</span>{/if}
            </div>
            {#if item.description}<p class="muted small desc">{item.description}</p>{/if}
          </div>

          {#if state && $privateUpdates[item.id]}
            {@const update = $privateUpdates[item.id]}
            <div class="notice" role="alert">
              <strong>{$t('private.mandatoryVersion', { version: update.version })}</strong>
              <span class="small">
                {$t('private.restartToAvoid')}
                {update.grace_minutes > 0
                  ? $t('private.graceKick', { minutes: update.grace_minutes })
                  : $t('private.noLongerAccepted')}
              </span>
              {#if update.notes}<span class="small muted">{update.notes}</span>{/if}
            </div>
          {/if}

          {#if state}
            <div class="status">
              <div class="small">{progress.label}</div>
              <div
                class="bar"
                class:indeterminate={progress.fraction === null && state.stage !== 'running'}
              >
                <div
                  class="fill"
                  class:running={state.stage === 'running'}
                  style:width={state.stage === 'running'
                    ? '100%'
                    : `${(progress.fraction ?? 0) * 100}%`}
                />
              </div>
            </div>
          {/if}

          <div class="row actions">
            {#if state && $privateUpdates[item.id]}
              <button class="primary main" on:click={() => restartPrivate(item.id)}>
                {$t('private.restartUpdate')}
              </button>
            {:else if state}
              <button class="main" on:click={() => stop(item.id)}>
                {state.stage === 'running' ? $t('common.stop') : $t('common.cancel')}
              </button>
            {:else if item.version === 0}
              <button class="main" disabled title={$t('private.notPublishedYet')}>
                {$t('common.play')}
              </button>
            {:else if item.update_required}
              <button class="primary main" on:click={() => syncPrivate(item.id)}>
                {item.installed_version ? $t('private.updateMandatory') : $t('private.download')}
              </button>
            {:else}
              <button class="primary main" on:click={() => play(item)}>{$t('common.play')}</button>
            {/if}
            <button on:click={() => dispatch('console', item.id)}>{$t('instances.console')}</button>
            {#if installed}
              <button title={$t('nav.settings')} aria-label={$t('nav.settings')} on:click={() => (editing = installed)}>
                ⚙
              </button>
            {/if}
          </div>
        </article>
      {/each}

      {#each orphans as instance (instance.id)}
        <article class="card item">
          <div class="info">
            <div class="title">{instance.name}</div>
            <p class="muted small">{$t('private.noAccess')}</p>
          </div>
          <div class="row actions">
            <button class="danger main" on:click={() => forget(instance)}>
              {$t('private.forget')}
            </button>
          </div>
        </article>
      {/each}
    </div>
  {/if}
</section>

{#if joining}
  <Modal title={$t('private.joinTitle')} on:close={() => (joining = false)}>
    <p class="muted small">{$t('private.joinHelp')}</p>
    <label class="field">
      <span>{$t('private.link')}</span>
      <input bind:value={link} placeholder="https://takumilabs.org/i/…" spellcheck="false" />
    </label>
    <svelte:fragment slot="footer">
      <div class="spacer" />
      <button on:click={() => (joining = false)}>{$t('common.cancel')}</button>
      <button class="primary" disabled={sending || !link.trim()} on:click={join}>
        {sending ? $t('private.joining') : $t('private.join')}
      </button>
    </svelte:fragment>
  </Modal>
{/if}

{#if editing}
  <InstanceSettingsModal instance={editing} on:close={() => (editing = null)} />
{/if}

<style>
  .notice {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid rgba(255, 176, 32, 0.45);
    background: rgba(255, 176, 32, 0.1);
  }
  .private {
    margin-bottom: 26px;
  }
  .head {
    margin-bottom: 12px;
    gap: 8px;
    flex-wrap: wrap;
  }
  .eyebrow {
    color: var(--accent-hover);
    font-size: 10px;
    letter-spacing: 0.16em;
    font-weight: 650;
    margin-bottom: 4px;
  }
  h2 {
    font-size: 18px;
  }
  .list {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 350px), 1fr));
    gap: 14px;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 12px;
    border-color: rgba(220, 20, 60, 0.25);
  }
  .item.active {
    border-color: rgba(220, 20, 60, 0.55);
  }
  .item.with-cover {
    overflow: hidden;
    padding-top: 0;
  }
  /* The organizer's image, edge to edge above the title. */
  .cover {
    display: block;
    width: calc(100% + 36px);
    margin: 0 -18px -2px;
    aspect-ratio: 16 / 9;
    max-height: 190px;
    object-fit: cover;
    background: var(--surface-3);
  }
  .info {
    min-width: 0;
  }
  .title {
    font-size: 16px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tags {
    gap: 6px;
    margin-top: 5px;
    flex-wrap: wrap;
  }
  .desc {
    margin-top: 8px;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .status {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }
  .fill.running {
    background: var(--success);
  }
  .indeterminate .fill {
    width: 35% !important;
    animation: slide 1.1s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(290%);
    }
  }
  .actions {
    gap: 8px;
    margin-top: auto;
    padding-top: 12px;
    border-top: 1px solid var(--border);
    flex-wrap: wrap;
  }
  .actions button {
    padding: 7px 11px;
  }
  .actions .main {
    flex: 1;
  }
  @container (max-width: 520px) {
    .actions .main {
      flex-basis: 100%;
    }
  }
</style>
