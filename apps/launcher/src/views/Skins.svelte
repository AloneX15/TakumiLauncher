<script>
  import { onDestroy, onMount } from 'svelte';
  import { invoke, pickFile } from '../lib/api.js';
  import { attempt, toast } from '../lib/stores.js';
  import { experience } from '../lib/experience.js';
  import { t } from '../lib/i18n.js';

  // Skin y capa de la cuenta Takumi. Se guardan en la web y el mod Takumi Skins (que el launcher instala solo) las
  // muestra en cualquier mundo o servidor a quien juegue desde Takumi Launcher.
  let skin = { model: 'classic', skin: null, cape: null };
  let loading = true;
  let busy = false;
  let canvas;
  let viewer = null;
  let disposed = false;
  const motionPreference = window.matchMedia('(prefers-reduced-motion: reduce)');
  let systemReducedMotion = motionPreference.matches;
  $: if (viewer) {
    viewer.autoRotate = !$experience.reducedMotion && !systemReducedMotion;
    if (viewer.animation)
      viewer.animation.paused = $experience.reducedMotion || systemReducedMotion;
  }

  onMount(() => {
    const updateMotion = (event) => {
      systemReducedMotion = event.matches;
    };
    motionPreference.addEventListener('change', updateMotion);
    return () => motionPreference.removeEventListener('change', updateMotion);
  });

  onMount(async () => {
    const loaded = await attempt(invoke('get_skin'));
    if (disposed) return;
    if (loaded) skin = loaded;
    loading = false;
    try {
      const skinview3d = await import('skinview3d');
      if (disposed) return;
      viewer = new skinview3d.SkinViewer({ canvas, width: 260, height: 340 });
      viewer.autoRotate = true;
      viewer.autoRotateSpeed = 0.6;
      viewer.animation = new skinview3d.WalkingAnimation();
      viewer.animation.speed = 0.6;
      show(skin);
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

  function show(current) {
    if (!viewer) return;
    if (current.skin)
      viewer.loadSkin(current.skin, { model: current.model === 'slim' ? 'slim' : 'default' });
    else viewer.loadSkin(null);
    viewer.loadCape(current.cape ?? null);
  }

  $: show(skin);

  async function run(promise, success) {
    busy = true;
    const updated = await attempt(promise);
    busy = false;
    if (updated) {
      skin = updated;
      if (success) toast(success, 'success');
    }
  }

  async function upload(kind) {
    const path = await pickFile(kind === 'skin' ? $t('skins.skinFile') : $t('skins.capeFile'), ['png']);
    if (!path) return;
    await run(
      invoke('upload_skin', { path, kind, model: skin.model }),
      kind === 'skin' ? $t('skins.skinSaved') : $t('skins.capeSaved'),
    );
  }

  function setModel(model) {
    if (model !== skin.model) run(invoke('set_skin_model', { model }));
  }

  function remove(kind) {
    run(invoke('delete_skin', { kind }), kind === 'skin' ? $t('skins.skinRemoved') : $t('skins.capeRemoved'));
  }
</script>

<header>
  <h1>{$t('nav.skins')}</h1>
  <p class="muted">{$t('skins.intro')}</p>
</header>

<section class="card layout">
  <div class="preview" aria-label={$t('skins.preview')}>
    <canvas bind:this={canvas}></canvas>
    {#if !loading && !skin.skin}
      <p class="muted small hint">{$t('skins.noSkin')}</p>
    {/if}
  </div>

  <div class="controls">
    <div class="group">
      <h3>{$t('skins.skin')}</h3>
      <p class="muted small">{$t('skins.skinFormat')}</p>
      <div class="row">
        <button class="primary" disabled={busy || loading} on:click={() => upload('skin')}>
          {skin.skin ? $t('skins.changeSkin') : $t('skins.uploadSkin')}
        </button>
        {#if skin.skin}
          <button class="ghost danger" disabled={busy} on:click={() => remove('skin')}>
            {$t('common.remove')}
          </button>
        {/if}
      </div>
    </div>

    <div class="group">
      <h3>{$t('skins.arms')}</h3>
      <div class="row" role="group" aria-label={$t('skins.armsModel')}>
        <button
          class:primary={skin.model === 'classic'}
          aria-pressed={skin.model === 'classic'}
          disabled={busy || loading}
          on:click={() => setModel('classic')}
        >
          {$t('skins.classic')}
        </button>
        <button
          class:primary={skin.model === 'slim'}
          aria-pressed={skin.model === 'slim'}
          disabled={busy || loading}
          on:click={() => setModel('slim')}
        >
          {$t('skins.slim')}
        </button>
      </div>
    </div>

    <div class="group">
      <h3>{$t('skins.cape')}</h3>
      <p class="muted small">{$t('skins.capeFormat')}</p>
      <div class="row">
        <button class="primary" disabled={busy || loading} on:click={() => upload('cape')}>
          {skin.cape ? $t('skins.changeCape') : $t('skins.uploadCape')}
        </button>
        {#if skin.cape}
          <button class="ghost danger" disabled={busy} on:click={() => remove('cape')}>
            {$t('common.remove')}
          </button>
        {/if}
      </div>
    </div>

    <p class="muted small">{$t('skins.microsoftLink')}</p>
  </div>
</section>

<style>
  header {
    margin-bottom: 22px;
  }
  .layout {
    display: flex;
    gap: 28px;
    flex-wrap: wrap;
    align-items: flex-start;
  }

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

  .hint {
    position: absolute;
    inset: auto 12px 12px;
    text-align: center;
  }

  .controls {
    flex: 1;
    min-width: min(240px, 100%);
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .group h3 {
    margin: 0 0 4px;
  }

  .group p {
    margin: 0 0 8px;
  }

  .row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  @container (max-width: 600px) {
    .layout {
      justify-content: center;
      gap: 20px;
    }
    .controls {
      flex-basis: 100%;
    }
  }
</style>
