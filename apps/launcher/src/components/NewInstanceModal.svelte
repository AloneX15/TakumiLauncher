<script>
  import { createEventDispatcher, onMount } from 'svelte';
  import { invoke } from '../lib/api.js';
  import {
    loaderBetaToggleLabel,
    loaderName,
    loaderVersionLabel,
    loaderVersionTag,
  } from '../lib/format.js';
  import { attempt, refreshInstances, settingsView, toast } from '../lib/stores.js';
  import Modal from './Modal.svelte';
  import { t } from '../lib/i18n.js';

  const dispatch = createEventDispatcher();
  const LOADERS = ['vanilla', 'fabric', 'quilt', 'forge', 'neoforge'];
  const LATEST = '';

  let versions = [];
  let loadingVersions = true;
  let showSnapshots = $settingsView?.settings.show_snapshots ?? false;
  let version = '';
  let loader = 'vanilla';
  let loaderVersions = [];
  let loaderVersion = LATEST;
  let loadingLoader = false;
  // Only stable loader versions are listed until the player asks for the betas.
  let showBetas = false;
  let name = '';
  let nameEdited = false;
  let creating = false;
  // Takumi Skins is recommended: without it the player sees neither their own skin nor anyone else's from Takumi.
  let useSkins = true;
  let confirmingNoSkins = false;
  /** null while checking, true/false from the mod's release index, 'unknown' when it cannot be read. */
  let skinsSupport = null;

  $: hasStable = loaderVersions.some((v) => v.stable);
  $: hasBetas = loaderVersions.some((v) => !v.stable);
  // A Minecraft version whose builds are all betas lists them anyway: there would be nothing to pick otherwise.
  $: shownLoaderVersions = loaderVersions.filter(
    (v) => v.stable || showBetas || !hasStable || v.version === loaderVersion,
  );
  $: visibleVersions = versions.filter(
    (v) => v.kind === 'release' || showSnapshots || v.id === version,
  );
  $: suggestedName = version
    ? loader === 'vanilla'
      ? `Minecraft ${version}`
      : `${loaderName(loader)} ${version}`
    : '';
  $: if (!nameEdited) name = suggestedName;
  $: loadLoaderVersions(loader, version);
  $: checkSkinsSupport(loader, version);
  $: skinsPossible = loader !== 'vanilla';
  $: willUseSkins = useSkins && skinsPossible;
  // Turning it back on (or picking a loader) answers the second question.
  $: if (willUseSkins) confirmingNoSkins = false;
  $: loaderUnavailable = loader !== 'vanilla' && !loadingLoader && loaderVersions.length === 0;
  $: canCreate =
    Boolean(version && name.trim()) && !creating && !loadingLoader && !loaderUnavailable;

  onMount(async () => {
    const list = await attempt(invoke('get_versions'));
    loadingVersions = false;
    if (list) {
      versions = list.versions;
      version = list.latest_release;
    }
  });

  // Guards against a slow response for a previous selection overwriting
  // the list for the current one.
  let request = 0;
  async function loadLoaderVersions(currentLoader, currentVersion) {
    const id = ++request;
    loaderVersions = [];
    loaderVersion = LATEST;
    if (currentLoader === 'vanilla' || !currentVersion) {
      loadingLoader = false;
      return;
    }
    loadingLoader = true;
    const list = await attempt(
      invoke('get_loader_versions', { loader: currentLoader, version: currentVersion }),
    );
    if (id !== request) return;
    loaderVersions = list ?? [];
    loadingLoader = false;
  }

  let supportRequest = 0;
  async function checkSkinsSupport(currentLoader, currentVersion) {
    const id = ++supportRequest;
    skinsSupport = null;
    if (currentLoader === 'vanilla' || !currentVersion) return;
    let supported;
    try {
      supported = await invoke('takumi_skins_support', {
        loader: currentLoader,
        version: currentVersion,
      });
    } catch {
      supported = null;
    }
    if (id === supportRequest) skinsSupport = supported ?? 'unknown';
  }

  /** First press: if Takumi Skins is off, ask once more before creating. */
  function requestCreate() {
    if (!willUseSkins && !confirmingNoSkins) {
      confirmingNoSkins = true;
      return;
    }
    create();
  }

  /** "Usar Takumi Skins" on the second question: Vanilla cannot load mods, so it switches to Fabric. */
  function keepSkins() {
    useSkins = true;
    confirmingNoSkins = false;
    if (loader === 'vanilla') {
      loader = 'fabric';
      toast(
        $t('newInstance.switchedToFabric'),
        'info',
      );
      return;
    }
    create();
  }

  async function create() {
    creating = true;
    try {
      await invoke('create_instance', {
        name,
        version,
        loader,
        loaderVersion: loaderVersion === LATEST ? null : loaderVersion,
        takumiSkins: willUseSkins,
      });
      await refreshInstances();
      dispatch('close');
    } catch (error) {
      toast(error, 'error');
    } finally {
      creating = false;
    }
  }
</script>

<Modal title={$t('instances.new')} on:close>
  <label class="field">
    <span>{$t('newInstance.name')}</span>
    <input
      bind:value={name}
      on:input={() => (nameEdited = true)}
      maxlength="64"
      placeholder={$t('newInstance.namePlaceholder')}
    />
  </label>

  <label class="field">
    <span>{$t('newInstance.minecraftVersion')}</span>
    <select bind:value={version} disabled={loadingVersions}>
      {#if loadingVersions}
        <option value="">{$t('newInstance.loadingVersions')}</option>
      {/if}
      {#each visibleVersions as v (v.id)}
        <option value={v.id}>
          {v.id}{v.kind === 'release' ? '' : ` (${v.kind.replace('_', ' ')})`}
        </option>
      {/each}
    </select>
  </label>
  <label class="row check">
    <input type="checkbox" bind:checked={showSnapshots} />
    <span>{$t('newInstance.showSnapshots')}</span>
  </label>

  <div class="field-label">{$t('newInstance.loader')}</div>
  <div class="segmented">
    {#each LOADERS as option}
      <button class:selected={loader === option} on:click={() => (loader = option)}>
        {loaderName(option)}
      </button>
    {/each}
  </div>

  {#if loader !== 'vanilla'}
    <label class="field">
      <span>{$t('newInstance.loaderVersion', { loader: loaderName(loader) })}</span>
      <select bind:value={loaderVersion} disabled={loadingLoader || loaderUnavailable}>
        {#if loadingLoader}
          <option value={LATEST}>{$t('common.loading')}</option>
        {:else if loaderUnavailable}
          <option value={LATEST}>{$t('newInstance.unavailableFor', { version })}</option>
        {:else}
          <option value={LATEST}>{$t('newInstance.latestStable')}</option>
          {#each shownLoaderVersions as v (v.version)}
            <option value={v.version}>
              {loaderVersionLabel(v.version, version)}{loaderVersionTag(loader, v.stable)}
            </option>
          {/each}
        {/if}
      </select>
    </label>
    {#if !loadingLoader && !loaderUnavailable && hasBetas}
      {#if hasStable}
        <label class="row check betas">
          <input type="checkbox" bind:checked={showBetas} />
          <span>{loaderBetaToggleLabel(loader)}</span>
        </label>
      {:else}
        <p class="muted small betas">
          {$t('newInstance.onlyBetas', { loader: loaderName(loader), version })}
        </p>
      {/if}
    {/if}
  {/if}

  <section class="skins" class:off={!willUseSkins}>
    <label class="row check-skins">
      <input type="checkbox" bind:checked={useSkins} disabled={!skinsPossible} />
      <span>
        <strong>{$t('newInstance.useSkins')}</strong>
        <span class="badge">{$t('newInstance.recommended')}</span>
      </span>
    </label>
    <p class="muted small">{$t('newInstance.skinsHelp')}</p>
    {#if !skinsPossible}
      <p class="note small">
        {$t('newInstance.skinsNeedLoader')}
        <button class="link" on:click={() => (loader = 'fabric')}>{$t('newInstance.useFabric')}</button>
      </p>
    {:else if useSkins && skinsSupport === false}
      <p class="note small">
        {$t('newInstance.skinsNotYet', { version, loader: loaderName(loader) })}
      </p>
    {/if}
  </section>

  {#if confirmingNoSkins}
    <div class="confirm" role="alertdialog" aria-labelledby="no-skins-title">
      <h3 id="no-skins-title">{$t('newInstance.confirmTitle')}</h3>
      <p>{$t('newInstance.confirmText')}</p>
      <p class="muted small">{$t('newInstance.confirmLater')}</p>
    </div>
  {/if}

  <svelte:fragment slot="footer">
    <div class="spacer" />
    {#if confirmingNoSkins}
      <button disabled={creating} on:click={create}>
        {creating ? $t('newInstance.creating') : $t('newInstance.createWithoutSkins')}
      </button>
      <button class="primary" disabled={creating} on:click={keepSkins}>
        {loader === 'vanilla' ? $t('newInstance.useFabricWithSkins') : $t('newInstance.useSkins')}
      </button>
    {:else}
      <button data-sound="off" on:click={() => dispatch('close')}>{$t('common.cancel')}</button>
      <button class="primary" disabled={!canCreate} on:click={requestCreate}>
        {creating ? $t('newInstance.creating') : $t('newInstance.create')}
      </button>
    {/if}
  </svelte:fragment>
</Modal>

<style>
  .check {
    margin: -6px 0 16px;
    color: var(--muted);
    font-size: 13px;
    cursor: pointer;
  }

  .betas {
    margin: -6px 0 14px;
    color: var(--muted);
    font-size: 13px;
  }

  .field-label {
    font-size: 12.5px;
    color: var(--muted);
    margin-bottom: 6px;
  }

  .segmented {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 6px;
    margin-bottom: 14px;
  }

  .segmented button {
    padding: 7px 4px;
  }

  .segmented button.selected {
    background: var(--accent-soft);
    border-color: var(--accent);
  }

  .skins {
    margin-top: 6px;
    padding: 12px 14px;
    border: 1px solid var(--accent);
    border-radius: 10px;
    background: var(--accent-soft);
  }

  .skins.off {
    border-color: var(--border);
    background: transparent;
  }

  .skins p {
    margin: 6px 0 0;
  }

  .check-skins {
    gap: 8px;
    cursor: pointer;
  }

  .badge {
    margin-left: 6px;
    padding: 1px 7px;
    border-radius: 999px;
    font-size: 11px;
    background: var(--accent);
    color: #fff;
  }

  .note {
    color: var(--muted);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
  }

  .confirm {
    margin-top: 14px;
    padding: 12px 14px;
    border: 1px solid var(--danger);
    border-radius: 10px;
  }

  .confirm h3 {
    margin: 0 0 6px;
  }

  .confirm p {
    margin: 0 0 6px;
  }
  @media (max-width: 480px) {
    .segmented {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .check-skins {
      flex-wrap: nowrap;
      align-items: flex-start;
    }
  }
</style>
