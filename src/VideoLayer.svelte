<script>
  // The video on air, contained in its box. The projector (`sound`) is the one that is heard and that reports the
  // end; the operator's preview plays the same file muted. Both jump only on play, pause and seek (`seq`), never on
  // unrelated state updates; the preview also catches up if it drifts.
  import { send, docFileUrl, videoPos } from './live.svelte.js';
  let { video, sound = false } = $props();
  let el = $state();
  let seq = null;

  const ended = () => sound && send({ cmd: 'video', play: false, pos: video.duration, hash: video.hash });

  function sync() {
    if (!el || !video) return;
    const pos = videoPos();
    const jump = video.seq !== seq;
    if (jump || (!sound && Math.abs(el.currentTime - pos) > 0.5)) {
      // A pause (Blank, Logo) must not skip what loading delayed: only a real move jumps.
      if (video.playing || Math.abs(el.currentTime - pos) > 1) el.currentTime = pos;
      seq = video.seq;
    }
    // Already over when this screen got here (a projector opened late): no `ended` event will come.
    if (video.playing && pos >= video.duration) ended();
    else if (video.playing && el.paused && !el.ended) el.play().catch((e) => console.warn('video:', e.message));
    else if (!video.playing && !el.paused) el.pause();
  }
  $effect(sync);
</script>

<!-- svelte-ignore a11y_media_has_caption -->
<video
  bind:this={el}
  src={docFileUrl(video.hash)}
  muted={!sound}
  playsinline
  preload="auto"
  onloadedmetadata={() => ((seq = null), sync())}
  onended={ended}
></video>

<style>
  video { width: 100%; height: 100%; object-fit: contain; display: block; }
</style>
