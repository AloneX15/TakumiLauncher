<script>
  import { LANGUAGES, locale, t } from '../lib/i18n.js';
  import { changeLanguage } from '../lib/stores.js';
  import Icon from './Icon.svelte';
</script>

<label class="language" title={$t('language.label')}>
  <Icon name="globe" size={16} />
  <select
    aria-label={$t('language.label')}
    value={$locale}
    on:change={(event) => changeLanguage(event.currentTarget.value)}
  >
    {#each LANGUAGES as language}
      <option value={language.id}>{language.name}</option>
    {/each}
  </select>
</label>

<style>
  .language {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 0 0 0 10px;
    color: var(--muted);
    font-size: 12px;
  }
  select {
    flex: 1;
    min-width: 0;
    padding: 7px 8px;
    font-size: 12px;
    background: transparent;
    border-color: transparent;
    color: var(--muted);
  }
  select:hover,
  select:focus-visible {
    border-color: var(--border);
    color: var(--text);
  }
</style>
