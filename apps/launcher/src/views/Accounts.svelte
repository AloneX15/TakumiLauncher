<script>
  import { invoke, openExternal } from '../lib/api.js';
  import { accounts, attempt, microsoftLogin, session, settingsView, toast } from '../lib/stores.js';
  import { t } from '../lib/i18n.js';
  import Icon from '../components/Icon.svelte';
  import MicrosoftLogo from '../components/MicrosoftLogo.svelte';

  let startingLogin = false;
  let confirmingRemoval = null;

  $: microsoftAvailable = $settingsView?.microsoft_login_available ?? false;
  $: hasMicrosoft = $accounts.accounts.some((a) => a.kind === 'microsoft');

  async function apply(promise) {
    const updated = await attempt(promise);
    if (updated) accounts.set(updated);
    return updated;
  }

  async function loginWithMicrosoft() {
    startingLogin = true;
    const url = await attempt(invoke('start_microsoft_login'));
    startingLogin = false;
    if (url) {
      microsoftLogin.set({ url });
      await attempt(openExternal(url));
    }
  }

  /** For players whose browser cannot come back to the launcher: a code typed on Microsoft's page. */
  async function loginWithCode() {
    startingLogin = true;
    const code = await attempt(invoke('start_microsoft_code_login'));
    startingLogin = false;
    if (code) {
      microsoftLogin.set(code);
      await attempt(openExternal(code.verification_uri));
    }
  }

  async function cancelLogin() {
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

  async function remove(id) {
    confirmingRemoval = null;
    await apply(invoke('remove_account', { id }));
  }
</script>

<header>
  <h1>{$t('nav.accounts')}</h1>
  <p class="muted">{$t('accounts.intro')}</p>
</header>

{#if $accounts.accounts.length > 0}
  <section class="card list">
    {#each $accounts.accounts as account (account.id)}
      <div class="row account">
        <label class="row pick">
          <input
            type="radio"
            name="active"
            checked={$accounts.active === account.id}
            on:change={() => apply(invoke('set_active_account', { id: account.id }))}
          />
          <div class="avatar">{account.username[0].toUpperCase()}</div>
          <div>
            <div class="username">{account.username}</div>
            <div class="muted small">
              {account.kind === 'microsoft' ? $t('accounts.microsoftPremium') : $t('account.takumi')}
            </div>
          </div>
        </label>
        <div class="spacer" />
        {#if account.kind !== 'microsoft'}
          <span class="muted small">{$t('accounts.automatic')}</span>
        {:else if confirmingRemoval === account.id}
          <button class="danger" on:click={() => remove(account.id)}>{$t('common.confirm')}</button>
          <button on:click={() => (confirmingRemoval = null)}>{$t('common.cancel')}</button>
        {:else}
          <button class="ghost danger" on:click={() => (confirmingRemoval = account.id)}>
            {$t('common.remove')}
          </button>
        {/if}
      </div>
    {/each}
  </section>
{/if}

<section class="card">
  <h2 class="row heading">
    {$t('account.microsoft')}
    {#if !microsoftAvailable}<span class="soon">{$t('common.comingSoon')}</span>{/if}
  </h2>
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
      <div class="row">
        <button on:click={() => attempt(openExternal($microsoftLogin.url))}>{$t('accounts.reopenPage')}</button>
        <button class="ghost" disabled={startingLogin} on:click={loginWithCode}>{$t('accounts.useCode')}</button>
        <div class="spacer" />
        <button on:click={cancelLogin}>{$t('common.cancel')}</button>
      </div>
    {/if}
  {:else if $microsoftLogin}
    <p class="muted">{$t('accounts.enterCode')}</p>
    <div class="code selectable">{$microsoftLogin.user_code}</div>
    <div class="row">
      <button on:click={copyCode}>{$t('accounts.copyCode')}</button>
      <button on:click={() => openExternal($microsoftLogin.verification_uri)}>
        {$t('accounts.reopenPage')}
      </button>
      <div class="spacer" />
      <span class="muted small">{$t('accounts.waiting')}</span>
      <button on:click={cancelLogin}>{$t('common.cancel')}</button>
    </div>
  {:else if microsoftAvailable}
    <p class="muted">{$t('accounts.microsoftIntro')}</p>
    <button class="microsoft" disabled={startingLogin} on:click={loginWithMicrosoft}>
      <MicrosoftLogo size={19} />
      {$t('login.microsoft')}
    </button>
    <p class="private muted small"><Icon name="lock" size={15} />{$t('accounts.browserPrivacy')}</p>
  {:else}
    <p class="muted">{$t('accounts.microsoftSoon')}</p>
    <button class="microsoft" disabled>
      <MicrosoftLogo size={19} />
      {$t('login.microsoft')}
    </button>
  {/if}
</section>

<section class="card">
  <h2>{$t('account.takumi')}</h2>
  <p class="muted">
    {$t('accounts.takumiIntro')}
    {#if $session}<strong class="selectable">{$session.username}</strong>{/if}.
    {$t('accounts.takumiUse')}
    {#if hasMicrosoft}{$t('accounts.microsoftFirst')}{/if}
  </p>
  <p class="muted small">{$t('accounts.nameFromWeb')}</p>
</section>

<style>
  header {
    margin-bottom: 22px;
  }

  section {
    margin-bottom: 16px;
    max-width: 720px;
  }

  section p {
    margin-bottom: 14px;
  }

  .list {
    padding: 6px 18px;
  }

  .account {
    padding: 12px 0;
  }

  .account + .account {
    border-top: 1px solid var(--border);
  }

  .pick {
    cursor: pointer;
    gap: 12px;
    flex-wrap: nowrap;
    min-width: 0;
  }

  .avatar {
    width: 36px;
    height: 36px;
    border-radius: 8px;
    background: var(--accent);
    color: #fff;
    display: grid;
    place-items: center;
    font-weight: 700;
    flex-shrink: 0;
  }

  .username {
    font-weight: 600;
  }
  /* Colours, type and proportions of Microsoft's own sign-in button. */
  .microsoft,
  .microsoft:hover:not(:disabled) {
    display: inline-flex;
    align-items: center;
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
  .heading {
    gap: 10px;
    align-items: center;
  }
  .soon {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent-hover);
  }
  .account,
  section > .row {
    flex-wrap: wrap;
  }
  @container (max-width: 520px) {
    .pick {
      flex-basis: 100%;
    }
    .account > .spacer,
    section > .row > .spacer {
      display: none;
    }
    section > .row > button {
      flex: 1 1 auto;
    }
    .code {
      font-size: 24px;
      padding: 16px 8px;
      letter-spacing: 0.1em;
    }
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
</style>
