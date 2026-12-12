<script>
  import { invoke, openExternal } from '../lib/api.js';
  import { attempt, microsoftLogin, settingsView, toast } from '../lib/stores.js';
  import { t } from '../lib/i18n.js';
  import Icon from './Icon.svelte';
  import MicrosoftLogo from './MicrosoftLogo.svelte';

  /** Full-width button, for the start screen. */
  export let wide = false;

  let starting = false;

  $: available = $settingsView?.microsoft_login_available ?? false;

  async function signIn() {
    starting = true;
    const url = await attempt(invoke('start_microsoft_login'));
    starting = false;
    if (url) {
      microsoftLogin.set({ url });
      await attempt(openExternal(url));
    }
  }

  /** For players whose browser cannot come back to the launcher: a code typed on Microsoft's page. */
  async function signInWithCode() {
    starting = true;
    const code = await attempt(invoke('start_microsoft_code_login'));
    starting = false;
    if (code) {
      microsoftLogin.set(code);
      await attempt(openExternal(code.verification_uri));
    }
  }

  async function cancel() {
    await attempt(invoke('cancel_microsoft_login'));
    microsoftLogin.set(null);
  }

  async function copyCode() {
    try {
      await navigator.clipboard.writeText($microsoftLogin.user_code);
      toast($t('accounts.codeCopied'), 'success');
    } catch {
      toast($t('accounts.copyFailed'), 'error');
    }
  }
</script>

<!-- Signing in with Microsoft: the button, then the wait for the browser (or the code fallback). -->
{#if $microsoftLogin?.url}
  <div class="progress" role="status">
    <span class="spinner" aria-hidden="true" />
    <div>
      <strong>{$microsoftLogin.verifying ? $t('accounts.verifyingTitle') : $t('accounts.browserTitle')}</strong>
      <p class="muted">{$microsoftLogin.verifying ? $t('accounts.verifyingText') : $t('accounts.browserText')}</p>
    </div>
  </div>
  {#if !$microsoftLogin.verifying}
    <p class="muted small">{$t('accounts.browserAddress')}</p>
    <div class="actions">
      <button on:click={() => attempt(openExternal($microsoftLogin.url))}>{$t('accounts.reopenPage')}</button>
      <button class="ghost" disabled={starting} on:click={signInWithCode}>{$t('accounts.useCode')}</button>
      <div class="spacer" />
      <button on:click={cancel}>{$t('common.cancel')}</button>
    </div>
  {/if}
{:else if $microsoftLogin}
  <p class="muted">{$t('accounts.enterCode')}</p>
  <div class="code selectable">{$microsoftLogin.user_code}</div>
  <div class="actions">
    <button on:click={copyCode}>{$t('accounts.copyCode')}</button>
    <button on:click={() => openExternal($microsoftLogin.verification_uri)}>
      {$t('accounts.reopenPage')}
    </button>
    <div class="spacer" />
    <span class="muted small">{$t('accounts.waiting')}</span>
    <button on:click={cancel}>{$t('common.cancel')}</button>
  </div>
{:else}
  <button class="microsoft" class:wide disabled={!available || starting} on:click={signIn}>
    <MicrosoftLogo size={19} />
    {$t('login.microsoft')}
  </button>
  {#if available}
    <p class="private muted small"><Icon name="lock" size={15} />{$t('accounts.browserPrivacy')}</p>
  {/if}
{/if}

<style>
  /* Colours, type and proportions of Microsoft's own sign-in button. */
  .microsoft,
  .microsoft:hover:not(:disabled) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    min-height: 41px;
    padding: 0 14px;
    border: 1px solid #8c8c8c;
    border-radius: 4px;
    background: #fff;
    color: #5e5e5e;
    font:
      600 15px/1 'Segoe UI',
      system-ui,
      sans-serif;
  }
  .microsoft:hover:not(:disabled) {
    background: #f3f3f3;
  }
  .wide {
    width: 100%;
  }
  .private {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 12px 0 0;
  }
  .progress {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    margin-bottom: 14px;
  }
  .progress p {
    margin: 4px 0 0;
  }
  .spinner {
    flex-shrink: 0;
    width: 22px;
    height: 22px;
    margin-top: 2px;
    border: 2.5px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 900ms linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  p {
    margin-bottom: 14px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .code {
    font:
      700 30px/1 'Cascadia Mono',
      Consolas,
      monospace;
    letter-spacing: 0.18em;
    text-align: center;
    padding: 18px;
    margin-bottom: 14px;
    background: var(--bg);
    border: 1px dashed var(--border);
    border-radius: var(--radius);
  }
  @container (max-width: 520px) {
    .actions > .spacer {
      display: none;
    }
    .actions > button {
      flex: 1 1 auto;
    }
    .code {
      font-size: 24px;
      padding: 16px 8px;
      letter-spacing: 0.1em;
    }
  }
</style>
