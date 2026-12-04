<script>
  // One PDF page, framed as the live view says, filling its box. `report`: this is the live view on this device
  // (the operator's preview, the projector): keys and the preview drag move the page relative to what it draws.
  // pdf.js is loaded on first use, so phones (which never draw a PDF) don't download it.
  let { hash, page, view, crop = null, report = false } = $props();
  let el = $state();
  let W = $state(0), H = $state(0);
  let pv = $state(null);

  $effect(() => {
    let gone = false, made;
    import('./pdf.js').then(({ PageView }) => !gone && (pv = made = new PageView(el, report)));
    return () => ((gone = true), made?.destroy());
  });
  $effect(() => {
    pv?.set(hash, page, { fit: view.fit, zoom: view.zoom, cx: view.cx, cy: view.cy, trim: view.trim }, crop, W, H);
  });
</script>

<div class="page" bind:this={el} bind:clientWidth={W} bind:clientHeight={H}></div>

<style>
  .page { position: absolute; inset: 0; overflow: hidden; }
</style>
