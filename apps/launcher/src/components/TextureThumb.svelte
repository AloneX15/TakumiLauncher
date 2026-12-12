<script>
  // Flat front view of a skin or a cape: cheap enough for a whole gallery, unlike a 3D viewer for each.
  /** `data:` URL of the texture. */
  export let image;
  export let kind = 'skin';
  export let model = 'classic';

  let canvas;

  // [source x, source y, width, height, x, y]; the second half is the outer layer.
  const parts = (arm) => [
    [8, 8, 8, 8, 4, 0],
    [20, 20, 8, 12, 4, 8],
    [44, 20, arm, 12, 4 - arm, 8],
    [36, 52, arm, 12, 12, 8],
    [4, 20, 4, 12, 4, 20],
    [20, 52, 4, 12, 8, 20],
    [40, 8, 8, 8, 4, 0],
    [20, 36, 8, 12, 4, 8],
    [44, 36, arm, 12, 4 - arm, 8],
    [52, 52, arm, 12, 12, 8],
    [4, 36, 4, 12, 4, 20],
    [4, 52, 4, 12, 8, 20],
  ];

  function draw(target, url, slim) {
    if (!target) return;
    const source = new Image();
    source.onload = () => {
      if (url !== image) return;
      const context = target.getContext('2d');
      context.imageSmoothingEnabled = false;
      context.clearRect(0, 0, target.width, target.height);
      if (kind === 'cape') {
        const scale = source.width / 64;
        context.drawImage(source, scale, scale, 10 * scale, 16 * scale, 0, 0, target.width, target.height);
      } else {
        for (const [sx, sy, w, h, x, y] of parts(slim ? 3 : 4)) context.drawImage(source, sx, sy, w, h, x, y, w, h);
      }
    };
    source.src = url;
  }

  $: draw(canvas, image, model === 'slim');
</script>

<canvas
  bind:this={canvas}
  class={kind}
  width={kind === 'cape' ? 10 : 16}
  height={kind === 'cape' ? 16 : 32}
  aria-hidden="true"
></canvas>

<style>
  canvas {
    display: block;
    image-rendering: pixelated;
  }
  .skin {
    width: 48px;
    height: 96px;
  }
  .cape {
    width: 40px;
    height: 64px;
    border-radius: 3px;
  }
</style>
