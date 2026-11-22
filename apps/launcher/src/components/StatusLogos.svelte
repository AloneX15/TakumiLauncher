<script>
  import Logo from './Logo.svelte';
  import { t } from '../lib/i18n.js';
  import { accounts, checkWeb, settingsView, webStatus } from '../lib/stores.js';

  // Each logo is in colour when that service is connected and grey when it is not.
  // Until the first check answers, assume connected rather than flashing grey at start-up.
  $: takumiOn = $webStatus.status === 'connected' || $webStatus.status === 'unknown';
  $: takumiTitle = $webStatus.checking
    ? $t('status.takumiChecking')
    : takumiOn
      ? `${$t('status.takumiOn')}${$webStatus.latency_ms != null ? ` · ${$webStatus.latency_ms} ms` : ''}`
      : `${$t('status.takumiOff')}${$webStatus.message ? `\n${$webStatus.message}` : ''}`;

  $: microsoftOn = $accounts.accounts.some((a) => a.kind === 'microsoft');
  $: microsoftTitle = microsoftOn
    ? $t('status.microsoftOn')
    : $settingsView?.microsoft_login_available
      ? $t('status.microsoftOff')
      : $t('status.microsoftSoon');
</script>

<div class="status-logos">
  <button
    class="ghost status"
    title={`${takumiTitle}\n${$t('status.clickToCheck')}`}
    aria-label={`${takumiOn ? $t('status.takumiOn') : $t('status.takumiOff')}. ${$t('status.checkAgain')}`}
    aria-busy={$webStatus.checking}
    disabled={$webStatus.checking}
    on:click={() => checkWeb()}
  >
    <Logo size={22} muted={!takumiOn} />
  </button>
  <span
    class="status"
    class:off={!microsoftOn}
    role="img"
    title={microsoftTitle}
    aria-label={microsoftTitle}
  >
    <svg width="18" height="18" viewBox="0 0 21 21" aria-hidden="true">
      <rect x="0" y="0" width="10" height="10" fill="#f25022" />
      <rect x="11" y="0" width="10" height="10" fill="#7fba00" />
      <rect x="0" y="11" width="10" height="10" fill="#00a4ef" />
      <rect x="11" y="11" width="10" height="10" fill="#ffb900" />
    </svg>
  </span>
</div>

<style>
  .status-logos {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 4px;
  }
  .status {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border-radius: 8px;
    transition:
      filter 200ms ease,
      opacity 200ms ease;
  }
  .status:disabled {
    cursor: progress;
    opacity: 1;
  }
  .status.off {
    filter: grayscale(1);
    opacity: 0.45;
  }
</style>
