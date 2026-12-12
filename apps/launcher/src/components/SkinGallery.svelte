<script>
  import { createEventDispatcher } from 'svelte';
  import { t } from '../lib/i18n.js';
  import { timeAgo } from '../lib/format.js';
  import Icon from './Icon.svelte';
  import TextureThumb from './TextureThumb.svelte';

  /** `[{ id, image, model, name, used_at }]`, the last used first. */
  export let skins = [];
  /** Id of the skin in the preview. */
  export let selected = null;
  /** Ids the accounts wear now. */
  export let takumi = null;
  export let minecraft = null;
  export let disabled = false;

  const dispatch = createEventDispatcher();
  let confirming = null;

  function remove(id) {
    confirming = null;
    dispatch('remove', id);
  }
</script>

<section class="card">
  <h2>{$t('skins.gallery')}</h2>
  <p class="muted small">{skins.length ? $t('skins.galleryIntro') : $t('skins.galleryEmpty')}</p>
  {#if skins.length}
    <ul>
      {#each skins as skin (skin.id)}
        {@const label = skin.name ?? $t('skins.unnamed')}
        <li class:selected={skin.id === selected}>
          <button
            class="pick"
            {disabled}
            aria-pressed={skin.id === selected}
            title={label}
            on:click={() => dispatch('choose', skin)}
          >
            <TextureThumb image={skin.image} model={skin.model} />
            <span class="name">{label}</span>
            <span class="muted when">{timeAgo(skin.used_at)}</span>
            {#if skin.id === takumi || skin.id === minecraft}
              <span class="worn">
                {#if skin.id === takumi}<span class="badge accent">Takumi</span>{/if}
                {#if skin.id === minecraft}<span class="badge success">Minecraft</span>{/if}
              </span>
            {/if}
          </button>
          {#if confirming === skin.id}
            <div class="confirm">
              <button class="danger" {disabled} on:click={() => remove(skin.id)}>{$t('common.remove')}</button>
              <button on:click={() => (confirming = null)}>{$t('common.cancel')}</button>
            </div>
          {:else}
            <button
              class="ghost forget"
              {disabled}
              title={$t('skins.forget')}
              aria-label={$t('skins.forgetNamed', { name: label })}
              on:click={() => (confirming = skin.id)}
            >
              <Icon name="close" size={14} />
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  h2 {
    margin-bottom: 4px;
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(124px, 1fr));
    gap: 12px;
    margin: 14px 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    position: relative;
  }
  .pick {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 14px 8px 10px;
  }
  .selected .pick {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .name {
    max-width: 100%;
    margin-top: 8px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .when {
    font-size: 11.5px;
  }
  .worn {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 4px;
    margin-top: 6px;
  }
  .forget {
    position: absolute;
    top: 4px;
    right: 4px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    min-height: 0;
    padding: 0;
    color: var(--muted);
  }
  .confirm {
    position: absolute;
    inset: auto 6px 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px;
    border-radius: 8px;
    background: var(--surface);
    box-shadow: var(--shadow-card);
  }
</style>
