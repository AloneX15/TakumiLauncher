<script>
  import { onDestroy, onMount } from 'svelte';
  import { experience } from '../lib/experience.js';
  import { t } from '../lib/i18n.js';

  // 3D preview. skinview3d is only downloaded when this is first shown.
  /** `data:` URL or null. */
  export let skin = null;
  export let cape = null;
  export let model = 'classic';

  let canvas;
  let viewer = null;
  let disposed = false;
  const motionPreference = window.matchMedia('(prefers-reduced-motion: reduce)');
  let systemReducedMotion = motionPreference.matches;
  $: if (viewer) {
    viewer.autoRotate = !$experience.reducedMotion && !systemReducedMotion;
    if (viewer.animation) viewer.animation.paused = $experience.reducedMotion || systemReducedMotion;
  }

  onMount(() => {
    const updateMotion = (event) => {
      systemReducedMotion = event.matches;
    };
    motionPreference.addEventListener('change', updateMotion);
    return () => motionPreference.removeEventListener('change', updateMotion);
  });

  onMount(async () => {
    try {
      const skinview3d = await import('skinview3d');
      if (disposed) return;
      const created = new skinview3d.SkinViewer({ canvas, width: 260, height: 340 });
      created.autoRotateSpeed = 0.6;
      created.animation = new skinview3d.WalkingAnimation();
      created.animation.speed = 0.6;
      viewer = created;
    } catch {
      viewer = null;
    }
  });

  onDestroy(() => {
    disposed = true;
    // Release the WebGL context (and its GPU memory) now instead of whenever it is garbage collected.
    viewer?.renderer?.forceContextLoss?.();
    viewer?.dispose();
  });

  $: viewer?.loadSkin(skin, { model: model === 'slim' ? 'slim' : 'default' });
  $: viewer?.loadCape(cape);
</script>

<div class="preview" role="img" aria-label={$t('skins.preview')}>
  <canvas bind:this={canvas}></canvas>
  <slot />
</div>

<style>
  .preview {
    position: relative;
    width: min(260px, 100%);
    aspect-ratio: 260 / 340;
    flex-shrink: 0;
    border-radius: 12px;
    background: radial-gradient(ellipse at 50% 30%, var(--accent-soft), transparent 70%), var(--bg);
    border: 1px solid var(--border);
  }

  canvas {
    display: block;
    max-width: 100%;
    height: auto !important;
  }
</style>
