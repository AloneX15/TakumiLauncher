<script>
  import { invoke, openExternal } from '../lib/api.js';
  import { accounts, appInfo, attempt, checkWeb, microsoftLogin, session, settingsView, webStatus } from '../lib/stores.js';
  import Logo from '../components/Logo.svelte';
  import MicrosoftLogo from '../components/MicrosoftLogo.svelte';
  import MicrosoftSignIn from '../components/MicrosoftSignIn.svelte';
  import LegalNotice from '../components/LegalNotice.svelte';
  import { t } from '../lib/i18n.js';

  let user = '';
  let password = '';
  let code = '';
  let signingIn = false;
  /** 'password' first; 'code' when the account has two-step verification (2FA). */
  let step = 'password';
  /** Typing a single-use recovery code instead of the code from the authenticator app. */
  let recovery = false;
  let wrongCode = false;

  $: canSubmit =
    !signingIn && (step === 'password' ? user.trim().length > 0 && password.length > 0 : code.trim().length > 0);
  $: webUrl = $appInfo?.web_url ?? 'http://localhost:5173';
  // The Takumi logo turns grey while the server cannot be reached.
  $: offline = !['connected', 'unknown'].includes($webStatus.status);
  // Microsoft comes first when the player wants: the account is kept, and Takumi is still needed to get in.
  $: microsoftAvailable = $settingsView?.microsoft_login_available ?? false;
  $: microsoftAccount = $accounts.accounts.find((a) => a.kind === 'microsoft');

  async function login() {
    signingIn = true;
    const result = await attempt(
      invoke('takumi_login', { user, password, code: step === 'code' ? code : null }),
    );
    signingIn = false;
    if (result?.status === 'signed_in') {
      reset();
      session.set(result.session);
    } else if (result?.status === 'two_factor_required') {
      // Right password: it stays in memory only until the code is accepted or the user goes back.
      step = 'code';
      wrongCode = result.wrong_code;
      code = '';
    } else if (!result) {
      // A failed sign-in may mean the server is down: refresh the logo.
      void checkWeb();
    }
  }

  /** Back to the password step, forgetting the password and the code. */
  function reset() {
    step = 'password';
    password = '';
    code = '';
    recovery = false;
    wrongCode = false;
  }

  function toggleRecovery() {
    recovery = !recovery;
    code = '';
    wrongCode = false;
  }

  /** Focus the code field as soon as the step appears. */
  function focus(node) {
    node.focus();
  }

</script>

<!-- Theme, language and sound live in Ajustes; until then they follow the system. -->
<div class="screen">
  <div class="card panel">
    <div class="brand">
      <button
        class="status"
        title={offline
          ? `${$t('status.takumiOff')}${$webStatus.message ? `\n${$webStatus.message}` : ''}\n${$t('status.clickToCheck')}`
          : $t('status.takumiOn')}
        aria-label={offline ? `${$t('status.takumiOff')}. ${$t('status.checkAgain')}` : $t('status.takumiOn')}
        disabled={$webStatus.checking}
        on:click={() => checkWeb()}
      >
        <Logo size={44} muted={offline} />
      </button>
      <div>
        <div class="name">TAKUMI</div>
        <div class="muted small">{offline ? $t('login.serverOffline') : 'Launcher'}</div>
      </div>
    </div>

    {#if step === 'password' && $microsoftLogin}
      <h1>{$t('login.microsoft')}</h1>
      <p class="muted">{$t('login.microsoftThen')}</p>
      <MicrosoftSignIn />
    {:else if step === 'password'}
      <h1>{$t('login.title')}</h1>
      {#if microsoftAccount}
        <div class="linked" role="status">
          <MicrosoftLogo size={20} />
          <div>
            <strong>{$t('login.microsoftLinked', { name: microsoftAccount.username })}</strong>
            <p class="muted small">{$t('login.microsoftNext')}</p>
          </div>
        </div>
      {:else}
        <p class="muted">{$t('login.intro')}</p>
      {/if}

      <form on:submit|preventDefault={login}>
        <label class="field">
          <span>{$t('login.user')}</span>
          <input bind:value={user} autocomplete="username" spellcheck="false" maxlength="64" />
        </label>
        <label class="field">
          <span>{$t('login.password')}</span>
          <input type="password" bind:value={password} autocomplete="current-password" />
        </label>
        <button class="primary wide" disabled={!canSubmit}>
          {signingIn ? $t('login.signingIn') : $t('login.submit')}
        </button>
      </form>

      {#if microsoftAvailable && !microsoftAccount}
        <div class="divider muted small"><span>{$t('login.or')}</span></div>
        <MicrosoftSignIn wide />
      {/if}

      <p class="register muted">
        {$t('login.noAccount')}
        <button class="link" on:click={() => openExternal(`${webUrl}/registro`)}>
          {$t('login.register')}
        </button>
      </p>
    {:else}
      <h1>{$t('login.twoFactorTitle')}</h1>
      <p class="muted">{recovery ? $t('login.recoveryIntro') : $t('login.twoFactorIntro')}</p>

      <form on:submit|preventDefault={login}>
        {#if wrongCode}<p class="error small" role="alert">{$t('login.wrongCode')}</p>{/if}
        <label class="field">
          <span>{recovery ? $t('login.recoveryCode') : $t('login.code')}</span>
          {#if recovery}
            <input bind:value={code} use:focus autocomplete="off" spellcheck="false" maxlength="20" placeholder="xxxxx-xxxxx" />
          {:else}
            <input
              bind:value={code}
              use:focus
              inputmode="numeric"
              autocomplete="one-time-code"
              maxlength="7"
              placeholder="123456"
            />
          {/if}
        </label>
        <button class="primary wide" disabled={!canSubmit}>
          {signingIn ? $t('login.verifying') : $t('login.verify')}
        </button>
      </form>

      <div class="code-actions small">
        <button class="link" on:click={toggleRecovery}>
          {recovery ? $t('login.useApp') : $t('login.useRecovery')}
        </button>
        <button class="link" on:click={reset}>{$t('common.back')}</button>
      </div>
      <p class="lost muted small">{$t('login.lostAccess')}</p>
    {/if}
  </div>

  <LegalNotice compact />

  {#if $appInfo}
    <div class="version muted small">v{$appInfo.version}</div>
  {/if}
</div>

<style>
  .screen {
    position: relative;
    overflow-y: auto;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 24px max(16px, env(safe-area-inset-right)) 24px max(16px, env(safe-area-inset-left));
    background: radial-gradient(circle at 50% 0%, var(--accent-soft), transparent 60%), var(--bg);
  }

  .panel {
    width: 100%;
    max-width: 410px;
    padding: 34px;
    border-top: 2px solid var(--accent);
    box-shadow:
      0 24px 80px rgba(0, 0, 0, 0.35),
      0 0 70px var(--accent-soft);
    animation: panel-enter 500ms var(--ease-out);
    margin-block: auto;
    flex-shrink: 0;
    container-type: inline-size;
  }
  @keyframes panel-enter {
    from {
      opacity: 0;
      transform: translateY(14px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 24px;
  }

  .name {
    font-weight: 750;
    letter-spacing: 0.14em;
  }

  .status,
  .status:hover:not(:disabled),
  .status:disabled {
    padding: 0;
    background: none;
    border: none;
    opacity: 1;
  }

  h1 + p {
    margin-bottom: 20px;
  }

  .wide {
    width: 100%;
    padding-top: 10px;
    padding-bottom: 10px;
  }

  .linked {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 12px 14px;
    margin-bottom: 20px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
  }
  .linked :global(svg) {
    flex-shrink: 0;
    margin-top: 1px;
  }
  .linked p {
    margin: 4px 0 0;
  }

  .divider {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 16px 0;
  }

  .divider::before,
  .divider::after {
    content: '';
    flex: 1;
    border-top: 1px solid var(--border);
  }

  .register {
    margin: 20px 0 0;
    text-align: center;
  }

  .link {
    background: none;
    border: none;
    padding: 0;
    color: var(--accent-hover);
    font-weight: 600;
  }

  .link:hover:not(:disabled) {
    background: none;
    text-decoration: underline;
  }

  .error {
    color: var(--danger);
    margin: 0 0 12px;
  }

  /* One per line: the Spanish recovery link is too long to share a line with "Volver". */
  .code-actions {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    margin-top: 16px;
  }

  /* Text links, not the 36px-tall buttons of app.css. */
  .code-actions .link {
    min-height: 0;
  }

  .lost {
    margin: 14px 0 0;
  }
  @media (max-width: 480px) {
    .panel {
      padding: 24px;
    }
    .brand {
      margin-bottom: 18px;
    }
  }
</style>
