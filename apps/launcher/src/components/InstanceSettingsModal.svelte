<script>
  import { createEventDispatcher } from 'svelte';
  import { invoke } from '../lib/api.js';
  import { loaderName, loaderVersionLabel } from '../lib/format.js';
  import { attempt, launches, refreshInstances, settingsView, toast } from '../lib/stores.js';
  import Modal from './Modal.svelte';
  import { t } from '../lib/i18n.js';

  export let instance;

  const dispatch = createEventDispatcher();
  const global = $settingsView?.settings;

  // Empty fields mean "use the global setting".
  let name = instance.name;
  let memory = instance.settings.memory_mb ?? '';
  let javaPath = instance.settings.java_path ?? '';
  let jvmArgs = instance.settings.jvm_args ?? '';
  let width = instance.settings.width ?? '';
  let height = instance.settings.height ?? '';
  let useSkins = instance.settings.takumi_skins !== false;
  let saving = false;
  let confirmingDelete = false;
  let duplicating = false;
  let repairing = false;

  $: busy = Boolean($launches[instance.id]);

  // What automatic memory would give this instance now (depends on the PC and its mods).
  let autoMemory = null;
  if (global?.memory_mode !== 'manual') {
    invoke('get_auto_memory', { id: instance.id })
      .then((mb) => (autoMemory = mb))
      .catch(() => {});
  }

  const numberOrNull = (value) => (value === '' || value == null ? null : Number(value));

  async function save() {
    saving = true;
    try {
      await invoke('update_instance', {
        id: instance.id,
        name,
        settings: {
          memory_mb: numberOrNull(memory),
          java_path: javaPath || null,
          jvm_args: jvmArgs || null,
          width: numberOrNull(width),
          height: numberOrNull(height),
          takumi_skins: useSkins ? null : false,
        },
      });
      await refreshInstances();
      dispatch('close');
    } catch (error) {
      toast(error, 'error');
    } finally {
      saving = false;
    }
  }

  async function duplicate() {
    duplicating = true;
    const copy = await attempt(invoke('duplicate_instance', { id: instance.id }));
    duplicating = false;
    if (copy) {
      await refreshInstances();
      toast($t('instanceSettings.duplicated', { name: copy.name }), 'success');
      dispatch('close');
    }
  }

  /** Re-hash every game file and download again whatever does not match. */
  async function repair() {
    repairing = true;
    const done = await attempt(invoke('repair_instance', { id: instance.id }).then(() => true));
    repairing = false;
    if (done)
      toast($t('instanceSettings.repaired'), 'success');
  }

  async function remove() {
    try {
      await invoke('delete_instance', { id: instance.id });
      await refreshInstances();
      dispatch('close');
    } catch (error) {
      toast(error, 'error');
    }
  }
</script>

<Modal title={$t('instanceSettings.title')} on:close>
  <p class="muted small summary">
    Minecraft {instance.minecraft_version}
    {#if instance.mod_loader !== 'vanilla'}
      · {loaderName(instance.mod_loader)}
      {loaderVersionLabel(instance.mod_loader_version, instance.minecraft_version)}
    {/if}
  </p>

  {#if instance.managed}
    <p class="muted small">{$t('instanceSettings.private')}</p>
  {:else}
    <label class="field">
      <span>{$t('newInstance.name')}</span>
      <input bind:value={name} maxlength="64" />
    </label>
  {/if}

  <label class="field">
    <span>{$t('instanceSettings.memory')}</span>
    <input
      type="number"
      min="512"
      step="256"
      bind:value={memory}
      placeholder={global?.memory_mode === 'manual'
        ? $t('instanceSettings.global', { value: global.memory_mb })
        : autoMemory
          ? $t('instanceSettings.auto', { value: autoMemory })
          : $t('settings.automatic')}
    />
  </label>

  <div class="pair">
    <label class="field">
      <span>{$t('instanceSettings.width')}</span>
      <input type="number" min="320" bind:value={width} placeholder={$t('settings.automatic')} />
    </label>
    <label class="field">
      <span>{$t('instanceSettings.height')}</span>
      <input type="number" min="240" bind:value={height} placeholder={$t('settings.automatic')} />
    </label>
  </div>

  <label class="field">
    <span>{$t('instanceSettings.java')}</span>
    <input
      bind:value={javaPath}
      placeholder={global?.java_path || $t('instanceSettings.javaAuto')}
      spellcheck="false"
    />
  </label>

  <label class="field">
    <span>{$t('instanceSettings.jvmArgs')}</span>
    <input bind:value={jvmArgs} placeholder={global?.jvm_args || $t('instanceSettings.none')} spellcheck="false" />
  </label>

  {#if instance.mod_loader !== 'vanilla'}
    <label class="row skins">
      <input type="checkbox" bind:checked={useSkins} />
      <span>{$t('instanceSettings.useSkins')}</span>
    </label>
    {#if !useSkins}
      <p class="muted small warn">{$t('instanceSettings.noSkins')}</p>
    {/if}
  {/if}

  <div class="row tools">
    {#if !instance.managed}
      <button on:click={() => attempt(invoke('open_instance_folder', { id: instance.id }))}>
        {$t('settings.openFolder')}
      </button>
      <button disabled={busy || duplicating} on:click={duplicate}>
        {duplicating ? $t('instanceSettings.duplicating') : $t('instanceSettings.duplicate')}
      </button>
    {/if}
    <button
      disabled={busy || repairing}
      title={$t('instanceSettings.repairTitle')}
      on:click={repair}
    >
      {repairing ? $t('instanceSettings.repairing') : $t('instanceSettings.repair')}
    </button>
  </div>

  <svelte:fragment slot="footer">
    {#if confirmingDelete}
      <button class="danger" on:click={remove}>{$t('instanceSettings.confirmDelete')}</button>
      <button on:click={() => (confirmingDelete = false)}>{$t('common.no')}</button>
    {:else}
      <button
        class="danger"
        disabled={busy}
        title={busy ? $t('instanceSettings.stopFirst') : ''}
        on:click={() => (confirmingDelete = true)}
      >
        {$t('common.delete')}
      </button>
    {/if}
    <div class="spacer" />
    <button data-sound="off" on:click={() => dispatch('close')}>{$t('common.cancel')}</button>
    <button class="primary" disabled={saving || !name.trim()} on:click={save}>{$t('common.save')}</button>
  </svelte:fragment>
</Modal>

<style>
  .summary {
    margin-bottom: 14px;
  }

  .tools {
    margin: 4px 0 8px;
  }

  .skins {
    gap: 8px;
    margin: 2px 0 6px;
    cursor: pointer;
  }

  .warn {
    margin: 0 0 10px;
  }

  .pair {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 12px;
  }
  .tools {
    flex-wrap: wrap;
  }
  @media (max-width: 480px) {
    .pair {
      grid-template-columns: minmax(0, 1fr);
      gap: 0;
    }
    .tools > button {
      flex: 1 1 auto;
    }
  }
</style>
