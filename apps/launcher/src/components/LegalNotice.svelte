<script>
  // The notice the Minecraft Usage Guidelines ask for: not official, who is responsible and how to reach them.
  import { t } from '../lib/i18n.js';

  /** Contact for the launcher (the guidelines do not accept chats or forums). */
  const CONTACT_EMAIL = 'marcellcasas150205@hotmail.com';

  /** One short block under the sign-in card instead of the full Ajustes section. */
  export let compact = false;
</script>

<div class="legal" class:compact>
  <p class="disclaimer">{$t('legal.disclaimer')}</p>
  <p>{$t('legal.publisher')}</p>
  <p>{$t('legal.contact')}: <span class="selectable">{CONTACT_EMAIL}</span></p>
</div>

<style>
  .legal p {
    margin: 0 0 6px;
  }

  .legal p:last-child {
    margin-bottom: 0;
  }

  .disclaimer {
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .compact {
    max-width: 410px;
    text-align: center;
    font-size: 11px;
    line-height: 1.45;
    color: var(--muted);
  }

  .compact p {
    margin-bottom: 2px;
  }
</style>
