<script>
  import { createEventDispatcher, onDestroy, onMount } from 'svelte';
  import { invoke, onFileDrop, pickFile } from '../lib/api.js';
  import { accounts, attempt, settingsView, toast } from '../lib/stores.js';
  import { edits, previewCape, retarget, usesMinecraft, usesTakumi, wanted } from '../lib/skinDraft.js';
  import { t } from '../lib/i18n.js';
  import Icon from '../components/Icon.svelte';
  import SkinGallery from '../components/SkinGallery.svelte';
  import SkinPreview from '../components/SkinPreview.svelte';
  import TextureThumb from '../components/TextureThumb.svelte';

  // Two skins live side by side: the Takumi one (kept on the website and shown by the Takumi Skins mod) and the
  // official one of the Microsoft account. Nothing is sent until the player saves what the preview shows.
  const dispatch = createEventDispatcher();

  let takumi = null;
  let takumiError = null;
  let minecraft = null;
  let minecraftError = null;
  let saved = [];
  let target = 'takumi';
  let draft = {};
  let saving = false;
  /** What went wrong in the last save, shown next to the button to try again. */
  let failures = [];
  let dropping = false;
  let disposed = false;

  $: microsoft = $accounts.accounts.filter((a) => a.kind === 'microsoft');
  $: microsoftId = (microsoft.find((a) => a.id === $accounts.active) ?? microsoft[0])?.id ?? null;
  $: void loadMinecraft(microsoftId);

  $: look = wanted(target, takumi, minecraft, draft);
  $: changes = edits(target, takumi, minecraft, draft);
  $: dirty = Boolean(changes.takumi || changes.minecraft);
  $: changedAccounts = [changes.takumi && 'Takumi', changes.minecraft && 'Minecraft'].filter(Boolean);
  $: ready = (!usesTakumi(target) || Boolean(takumi)) && (!usesMinecraft(target) || Boolean(minecraft));
  $: locked = saving || !ready;
  $: canRemove =
    Boolean(look.skin) &&
    Boolean((usesTakumi(target) && takumi?.skin) || (usesMinecraft(target) && minecraft?.skin) || draft.skin);

  async function loadTakumi() {
    takumiError = null;
    try {
      takumi = await invoke('get_skin');
    } catch (error) {
      takumi = null;
      takumiError = String(error);
    }
  }

  // The answer of an account that is no longer the selected one is ignored.
  let minecraftLoad = 0;
  async function loadMinecraft(accountId) {
    const load = ++minecraftLoad;
    minecraft = null;
    minecraftError = null;
    if (!accountId) {
      setTarget('takumi');
      return;
    }
    try {
      const loaded = await invoke('get_minecraft_skin', { accountId });
      if (load === minecraftLoad) minecraft = loaded;
    } catch (error) {
      if (load === minecraftLoad) minecraftError = String(error);
    }
  }

  async function loadSaved() {
    saved = (await attempt(invoke('list_saved_skins'))) ?? saved;
  }

  let stopDrop = () => {};
  onMount(async () => {
    void loadTakumi();
    void loadSaved();
    const stop = await onFileDrop(({ type, paths }) => {
      dropping = type === 'hover' && !locked;
      if (type === 'drop' && !locked && paths?.length) void tryOn('skin', paths[0]);
    });
    if (disposed) stop();
    else stopDrop = stop;
  });
  onDestroy(() => {
    disposed = true;
    minecraftLoad++;
    stopDrop();
  });

  function setTarget(next) {
    target = next;
    draft = retarget(draft, next);
  }

  function discard() {
    draft = {};
    failures = [];
    // With "both", two different skins are already a change by themselves.
    if (target === 'both') target = 'takumi';
  }

  async function choose(kind) {
    const path = await pickFile(kind === 'skin' ? $t('skins.skinFile') : $t('skins.capeFile'), ['png']);
    if (path) await tryOn(kind, path);
  }

  /** Put an image in the preview. */
  async function tryOn(kind, path) {
    const picked = await attempt(invoke('read_skin_file', { path, kind }));
    if (!picked) return;
    if (kind === 'cape') draft = { ...draft, cape: picked };
    else wear(picked);
  }

  function wear({ id, image, model, name }) {
    draft = { ...draft, skin: { id, image, name }, model };
  }

  async function save() {
    saving = true;
    failures = [];
    const pending = changes;
    const failed = [];
    if (pending.takumi) {
      try {
        takumi = await invoke('save_skin', pending.takumi);
      } catch (error) {
        failed.push($t('skins.failed', { account: 'Takumi', error }));
        await loadTakumi();
      }
    }
    if (pending.minecraft) {
      const accountId = minecraft.account_id;
      try {
        minecraft = await invoke('save_minecraft_skin', { accountId, ...pending.minecraft });
      } catch (error) {
        failed.push($t('skins.failed', { account: 'Minecraft', error }));
        await loadMinecraft(accountId);
      }
    }
    await loadSaved();
    saving = false;
    if (failed.length) {
      // The draft stays: saving again only sends what is still missing.
      failures = failed;
      return;
    }
    draft = {};
    toast(pending.minecraft ? $t('skins.savedMinecraft') : $t('skins.savedTakumi'), 'success');
  }

  async function forget(id) {
    saved = (await attempt(invoke('remove_saved_skin', { id }))) ?? saved;
  }
</script>

<header>
  <h1>{$t('nav.skins')}</h1>
  <p class="muted">{$t('skins.intro')}</p>
</header>

<section class="card layout">
  <SkinPreview skin={look.skin?.image ?? null} model={look.model} cape={previewCape(target, minecraft, look)}>
    {#if dropping}
      <div class="drop"><Icon name="upload" size={26} />{$t('skins.dropHere')}</div>
    {:else if dirty}
      <span class="badge warning unsaved">{$t('skins.unsaved')}</span>
    {:else if takumi && target === 'takumi' && !look.skin}
      <p class="muted small hint">{$t('skins.noSkin')}</p>
    {/if}
  </SkinPreview>

  <div class="controls">
    {#if microsoftId}
      <div class="group">
        <h3>{$t('skins.target')}</h3>
        <div class="row" role="group" aria-label={$t('skins.target')}>
          {#each [['takumi', 'Takumi'], ['minecraft', 'Minecraft'], ['both', $t('skins.both')]] as [id, label] (id)}
            <button
              class:selected={target === id}
              aria-pressed={target === id}
              disabled={saving || (usesMinecraft(id) && !minecraft) || (id === 'both' && !takumi)}
              on:click={() => setTarget(id)}
            >
              {label}
            </button>
          {/each}
        </div>
        <p class="muted small below">
          {#if target === 'takumi'}{$t('skins.targetTakumi')}
          {:else if target === 'minecraft'}{$t('skins.targetMinecraft', { name: minecraft?.username ?? '' })}
          {:else}{$t('skins.targetBoth', { name: minecraft?.username ?? '' })}{/if}
        </p>
        {#if minecraftError}
          <div class="problem small" role="alert">
            <span>{$t('skins.minecraftFailed', { error: minecraftError })}</span>
            <button on:click={() => loadMinecraft(microsoftId)}>{$t('common.retry')}</button>
          </div>
        {:else if !minecraft}
          <p class="muted small" role="status">{$t('skins.loadingMinecraft')}</p>
        {/if}
      </div>
    {:else}
      <p class="muted small">{$t('skins.targetTakumi')}</p>
      {#if $settingsView?.microsoft_login_available}
        <div class="connect small">
          <span>{$t('skins.connect')}</span>
          <button on:click={() => dispatch('accounts')}>{$t('skins.connectButton')}</button>
        </div>
      {/if}
    {/if}

    {#if takumiError}
      <div class="problem small" role="alert">
        <span>{$t('skins.takumiFailed', { error: takumiError })}</span>
        <button on:click={loadTakumi}>{$t('common.retry')}</button>
      </div>
    {/if}

    <div class="group">
      <h3>{$t('skins.skin')}</h3>
      <p class="muted small">{$t('skins.skinFormat')}</p>
      <div class="row">
        <button disabled={locked} on:click={() => choose('skin')}>{$t('skins.choose')}</button>
        {#if minecraft?.skin && usesTakumi(target) && minecraft.skin.id !== look.skin?.id}
          <button disabled={locked} on:click={() => wear({ ...minecraft.skin, model: minecraft.model })}>
            {$t('skins.fromMinecraft')}
          </button>
        {/if}
        {#if takumi?.skin && usesMinecraft(target) && takumi.skin.id !== look.skin?.id}
          <button disabled={locked} on:click={() => wear({ ...takumi.skin, model: takumi.model })}>
            {$t('skins.fromTakumi')}
          </button>
        {/if}
        {#if canRemove}
          <button class="ghost danger" disabled={locked} on:click={() => (draft = { ...draft, skin: null })}>
            {$t('common.remove')}
          </button>
        {/if}
      </div>
    </div>

    <div class="group">
      <h3>{$t('skins.arms')}</h3>
      <div class="row" role="group" aria-label={$t('skins.armsModel')}>
        {#each ['classic', 'slim'] as model (model)}
          <button
            class:selected={look.model === model}
            aria-pressed={look.model === model}
            disabled={locked || !look.skin}
            on:click={() => (draft = { ...draft, model })}
          >
            {model === 'slim' ? $t('skins.slim') : $t('skins.classic')}
          </button>
        {/each}
      </div>
    </div>

    {#if usesTakumi(target)}
      <div class="group">
        <h3>{$t('skins.cape')}</h3>
        <p class="muted small">{$t('skins.capeFormat')}</p>
        <div class="row">
          <button disabled={locked} on:click={() => choose('cape')}>{$t('skins.choose')}</button>
          {#if look.cape}
            <button class="ghost danger" disabled={locked} on:click={() => (draft = { ...draft, cape: null })}>
              {$t('common.remove')}
            </button>
          {/if}
        </div>
      </div>
    {/if}

    {#if usesMinecraft(target) && minecraft}
      <div class="group">
        <h3>{$t('skins.officialCape')}</h3>
        {#if minecraft.capes.length}
          <p class="muted small">{$t('skins.officialCapeIntro')}</p>
          <div class="capes" role="group" aria-label={$t('skins.officialCape')}>
            <button
              class:selected={!look.officialCape}
              aria-pressed={!look.officialCape}
              disabled={locked}
              on:click={() => (draft = { ...draft, officialCape: null })}
            >
              <span class="none"></span>
              <span class="cape-name">{$t('skins.noCape')}</span>
            </button>
            {#each minecraft.capes as cape (cape.id)}
              <button
                class:selected={look.officialCape === cape.id}
                aria-pressed={look.officialCape === cape.id}
                disabled={locked}
                title={cape.name}
                on:click={() => (draft = { ...draft, officialCape: cape.id })}
              >
                {#if cape.image}<TextureThumb kind="cape" image={cape.image} />{:else}<span class="none"></span>{/if}
                <span class="cape-name">{cape.name}</span>
              </button>
            {/each}
          </div>
        {:else}
          <p class="muted small">{$t('skins.noOfficialCapes')}</p>
        {/if}
      </div>
    {/if}

    {#if target === 'takumi' && microsoftId}
      <p class="muted small">{$t('skins.microsoftLink')}</p>
    {/if}
  </div>
</section>

<SkinGallery
  skins={saved}
  selected={look.skin?.id ?? null}
  takumi={takumi?.skin?.id ?? null}
  minecraft={minecraft?.skin?.id ?? null}
  disabled={locked}
  on:choose={(event) => wear(event.detail)}
  on:remove={(event) => forget(event.detail)}
/>

{#if dirty}
  <div class="card save save-bar" role="region" aria-label={$t('skins.unsaved')}>
    <div>
      <strong>{$t('skins.changes', { accounts: changedAccounts.join(' + ') })}</strong>
      {#if failures.length}
        {#each failures as failure}<p class="failure small" role="alert">{failure}</p>{/each}
      {:else if changes.minecraft}
        <p class="muted small">{$t('skins.changesMinecraft')}</p>
      {/if}
    </div>
    <div class="spacer"></div>
    <button disabled={saving} on:click={discard}>
      {$t('skins.discard')}
    </button>
    <button class="primary" disabled={locked} on:click={save}>
      {saving ? $t('skins.saving') : $t('skins.save')}
    </button>
  </div>
{/if}

<style>
  header {
    margin-bottom: 22px;
  }
  .layout {
    display: flex;
    gap: 28px;
    flex-wrap: wrap;
    align-items: flex-start;
    margin-bottom: 16px;
  }

  .hint {
    position: absolute;
    inset: auto 12px 12px;
    text-align: center;
  }
  .unsaved {
    position: absolute;
    top: 12px;
    left: 12px;
  }
  .drop {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 16px;
    text-align: center;
    font-weight: 600;
    border: 2px dashed var(--accent);
    border-radius: 12px;
    background: color-mix(in srgb, var(--bg) 82%, transparent);
  }

  .controls {
    flex: 1;
    min-width: min(240px, 100%);
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .group h3 {
    margin: 0 0 6px;
  }
  .group p {
    margin: 0 0 8px;
  }
  .group .below {
    margin: 8px 0 0;
  }

  .row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .connect,
  .problem {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 14px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--bg);
  }
  .connect span,
  .problem span {
    flex: 1 1 200px;
  }
  .problem {
    border-color: var(--danger);
  }
  .group .problem {
    margin-top: 10px;
  }

  .capes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));
    gap: 8px;
  }
  .capes button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 10px 6px 8px;
  }
  .selected,
  .selected:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .cape-name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }
  .none {
    width: 40px;
    height: 64px;
    border: 1px dashed var(--border);
    border-radius: 3px;
  }

  /* Always in reach, however long the gallery is. */
  .save {
    position: sticky;
    bottom: -10px;
    z-index: 5;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 16px;
    padding: 12px 16px;
    border-color: var(--accent);
    box-shadow: 0 -6px 30px rgba(0, 0, 0, 0.28);
  }
  /* Covers the page's bottom padding, so the gallery never shows under the bar. */
  .save::after {
    content: '';
    position: absolute;
    inset: calc(100% + 1px) -2px auto;
    height: 30px;
    background: var(--bg);
  }
  .failure {
    color: var(--danger);
  }
  /* Messages go above the bar instead of over its buttons. */
  :global(body:has(.save-bar) .toasts) {
    bottom: 110px;
  }
  .save > div:first-child {
    flex: 1 1 260px;
  }
  .save .spacer {
    flex: 0 1 0;
  }

  @container (max-width: 600px) {
    .layout {
      justify-content: center;
      gap: 20px;
    }
    .controls {
      flex-basis: 100%;
    }
    .save button {
      flex: 1 1 auto;
    }
  }
</style>
