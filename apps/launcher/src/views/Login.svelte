<script>
  import { invoke, openExternal } from '../lib/api.js';
  import { appInfo, attempt, checkWeb, session, webStatus } from '../lib/stores.js';
  import Logo from '../components/Logo.svelte';
  import SoundToggle from '../components/SoundToggle.svelte';
  import ThemeSelector from '../components/ThemeSelector.svelte';
  import LanguageSelector from '../components/LanguageSelector.svelte';
  import { t } from '../lib/i18n.js';

  let user = '';
  let password = '';
  let signingIn = false;

  $: canSubmit = user.trim().length > 0 && password.length > 0 && !signingIn;
  $: webUrl = $appInfo?.web_url ?? 'http://localhost:5173';
  // The Takumi logo turns grey while the server cannot be reached.
  $: offline = !['connected', 'unknown'].includes($webStatus.status);

  async function login() {
    signingIn = true;
    const result = await attempt(invoke('takumi_login', { user, password }));
    signingIn = false;
    if (result) {
      password = '';
      session.set(result);
    } else {
      // A failed sign-in may mean the server is down: refresh the logo.
      void checkWeb();
    }
  }

</script>

<div class="screen">
  <div class="utilities">
    <ThemeSelector />
    <div class="sound"><SoundToggle /><LanguageSelector /></div>
  </div>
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

    <h1>{$t('login.title')}</h1>
    <p class="muted">{$t('login.intro')}</p>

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

    <div class="divider muted small"><span>{$t('login.or')}</span></div>

    <button class="wide" disabled title={$t('common.comingSoon')}>
      {$t('login.microsoft')} · {$t('common.comingSoon')}
    </button>

    <p class="register muted">
      {$t('login.noAccount')}
      <button class="link" on:click={() => openExternal(`${webUrl}/registro`)}>
        {$t('login.register')}
      </button>
    </p>
  </div>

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
  }
  .utilities {
    width: 100%;
    max-width: 410px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 12px;
    margin-bottom: 10px;
    flex-shrink: 0;
  }
  .sound {
    display: grid;
    gap: 4px;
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
  @media (max-width: 480px) {
    .panel {
      padding: 24px;
    }
    .utilities {
      gap: 8px;
    }
    .brand {
      margin-bottom: 18px;
    }
  }
</style>
