<script>
  import { createEventDispatcher, onDestroy, onMount } from 'svelte';
  import { playCloseSound } from '../lib/experience.js';
  import { t } from '../lib/i18n.js';

  export let title;
  /** False while something that must not be interrupted is running. */
  export let closable = true;

  const dispatch = createEventDispatcher();
  const close = () => closable && dispatch('close');
  // Keep the overlay relative to the viewport, outside animated/query containers.
  function portal(node) {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }
  let dialog;
  onMount(() => {
    const previousFocus = document.activeElement;
    const controls = () =>
      [...dialog.querySelectorAll('button, input, select, textarea, a[href], [tabindex]')].filter(
        (element) => !element.disabled && element.tabIndex >= 0 && element.getClientRects().length,
      );
    const initial = dialog.querySelector(
      '.body input:not([disabled]), .body select:not([disabled])',
    );
    (initial ?? dialog).focus();
    const trapFocus = (event) => {
      if (event.key !== 'Tab') return;
      const elements = controls();
      const first = elements[0];
      const last = elements.at(-1);
      if (!first) {
        event.preventDefault();
        dialog.focus();
        return;
      }
      if (
        event.shiftKey &&
        (document.activeElement === first || document.activeElement === dialog)
      ) {
        event.preventDefault();
        last.focus();
      } else if (
        !event.shiftKey &&
        (document.activeElement === last || document.activeElement === dialog)
      ) {
        event.preventDefault();
        first.focus();
      }
    };
    dialog.addEventListener('keydown', trapFocus);
    return () => {
      dialog.removeEventListener('keydown', trapFocus);
      if (previousFocus instanceof HTMLElement && previousFocus.isConnected) previousFocus.focus();
    };
  });
  onDestroy(playCloseSound);
</script>

<svelte:window on:keydown={(e) => e.key === 'Escape' && close()} />

<!-- svelte-ignore a11y-click-events-have-key-events a11y-no-static-element-interactions -->
<div class="backdrop" use:portal on:mousedown|self={close}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-label={title}
    tabindex="-1"
    bind:this={dialog}
  >
    <header>
      <h2>{title}</h2>
      {#if closable}
        <button class="ghost close" data-sound="off" on:click={close} aria-label={$t('common.close')}>✕</button>
      {/if}
    </header>
    <div class="body">
      <slot />
    </div>
    <footer>
      <slot name="footer" />
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.6);
    display: grid;
    place-items: center;
    z-index: 50;
    padding: clamp(8px, 3vw, 24px);
    backdrop-filter: blur(6px);
    animation: backdrop-enter 180ms ease-out;
  }

  .dialog {
    width: min(520px, 100%);
    max-height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 14px;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.55);
    animation: dialog-enter 250ms var(--ease-out);
    min-height: 0;
    overflow: hidden;
  }
  @keyframes backdrop-enter {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }
  @keyframes dialog-enter {
    from {
      opacity: 0;
      transform: translateY(12px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 20px 0;
    gap: 12px;
    flex-shrink: 0;
  }

  header h2 {
    margin: 0;
    font-size: 17px;
  }

  .close {
    padding: 4px 9px;
    color: var(--muted);
  }

  .body {
    padding: 18px 20px 6px;
    overflow-y: auto;
    min-height: 0;
    overscroll-behavior: contain;
  }

  footer {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 20px 18px;
    flex-shrink: 0;
    flex-wrap: wrap;
  }
  @media (max-width: 480px) {
    header {
      padding: 12px 14px 0;
    }
    .body {
      padding: 14px 14px 6px;
    }
    footer {
      padding: 10px 14px 14px;
      gap: 8px;
    }
    footer :global(button) {
      flex: 1 1 auto;
    }
    footer :global(.spacer) {
      display: none;
    }
  }
</style>
