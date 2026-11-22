<script>
  import { experience } from '../lib/experience.js';
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n.js';

  const themes = [
    { value: 'light', icon: 'sun' },
    { value: 'dark', icon: 'moon' },
    { value: 'system', icon: 'monitor' },
  ];
</script>

<div class="themes" role="group" aria-label={$t('theme.label')}>
  {#each themes as theme}
    <button
      class:selected={$experience.theme === theme.value}
      aria-pressed={$experience.theme === theme.value}
      title={$t(`theme.title.${theme.value}`)}
      on:click={() => ($experience.theme = theme.value)}
    >
      <Icon name={theme.icon} size={16} /><span>{$t(`theme.${theme.value}`)}</span>
    </button>
  {/each}
</div>

<style>
  .themes {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 4px;
    padding: 4px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  button {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-height: 48px;
    padding: 7px 4px;
    border-color: transparent;
    background: transparent;
    color: var(--muted);
    font-size: 11px;
  }
  button.selected {
    background: var(--surface-2);
    border-color: var(--border);
    color: var(--accent-text);
    box-shadow: var(--shadow-sm);
  }
</style>
