<script>
  // Lucide icons (bundled, nothing downloaded at runtime). Decorative: the button's text is the label,
  // so the svg is aria-hidden. An icon-only button must carry its own aria-label.
  import {
    Plus, Ellipsis, FolderPlus, FolderOpen, Music, Book, Pencil, Keyboard, MonitorOff, Image, Monitor, X, Settings, Type, History,
    RotateCcw, ArrowLeft, ArrowUp, ArrowDown, Copy, Trash2, Scissors, Clipboard, RefreshCw, Check, Play, Palette,
    Download, Folder, Eye, List, CloudSync, CloudCheck, CloudOff, Columns3,
    Archive, Ban, Target, File, ZoomIn, ZoomOut, Maximize, Crop, Pause, Film,
    Languages, Save, ScrollText, Cloud, Smartphone,
  } from '@lucide/svelte';

  let { name } = $props();

  const I = {
    target: Target, archive: Archive, ban: Ban, plus: Plus, more: Ellipsis, 'folder-plus': FolderPlus, 'folder-open': FolderOpen, music: Music, book: Book, pencil: Pencil, keyboard: Keyboard,
    'screen-off': MonitorOff, image: Image, monitor: Monitor, x: X, gear: Settings, text: Type, history: History,
    undo: RotateCcw, 'arrow-left': ArrowLeft, 'arrow-up': ArrowUp, 'arrow-down': ArrowDown, copy: Copy, trash: Trash2,
    scissors: Scissors, clipboard: Clipboard, refresh: RefreshCw, check: Check, play: Play, palette: Palette,
    download: Download, folder: Folder, eye: Eye, list: List, 'cloud-sync': CloudSync, 'cloud-check': CloudCheck, 'cloud-off': CloudOff, columns: Columns3,
    file: File, 'zoom-in': ZoomIn, 'zoom-out': ZoomOut, maximize: Maximize, crop: Crop, pause: Pause, film: Film,
    languages: Languages, save: Save, log: ScrollText, cloud: Cloud, phone: Smartphone,
  };
  const Cmp = $derived(I[name]);
</script>

<Cmp class="icon" aria-hidden="true" />

<style>
  :global(svg.icon) { width: 1.2em; height: 1.2em; flex: none; vertical-align: -0.22em; }
</style>
