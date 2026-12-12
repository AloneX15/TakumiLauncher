<script>
  export let name;
  export let size = 18;
  const paths = {
    instances: 'M4 4h6v6H4z M14 4h6v6h-6z M4 14h6v6H4z M14 14h6v6h-6z',
    news: 'M5 4h14v16H5z M8 8h8 M8 12h8 M8 16h5',
    accounts: 'M16 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0 M4 21v-2a8 8 0 0 1 16 0v2',
    skins: 'M8 3 4 6l2 4 2-1v12h8V9l2 1 2-4-4-3c0 2-2 3-4 3S8 5 8 3z',
    settings:
      'M12 3v3 M12 18v3 M3 12h3 M18 12h3 M5.6 5.6l2.1 2.1 M16.3 16.3l2.1 2.1 M5.6 18.4l2.1-2.1 M16.3 7.7l2.1-2.1 M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0',
    sound: 'M11 4 6 8H3v8h3l5 4z M15 8a6 6 0 0 1 0 8 M18 5a10 10 0 0 1 0 14',
    muted: 'M11 4 6 8H3v8h3l5 4z M16 9l6 6 M22 9l-6 6',
    play: 'm9 5 11 7-11 7z',
    box: 'm12 3 9 5v8l-9 5-9-5V8z M3 8l9 5 9-5 M12 13v8 M7.5 5.5l9 5',
    plus: 'M12 5v14 M5 12h14',
    close: 'M6 6l12 12 M18 6 6 18',
    upload: 'M12 16V4 M7 9l5-5 5 5 M4 16v4h16v-4',
    lock: 'M6 11h12v9H6z M8.5 11V8a3.5 3.5 0 0 1 7 0v3',
    sun: 'M12 8a4 4 0 1 1 0 8 4 4 0 0 1 0-8 M12 2v2 M12 20v2 M2 12h2 M20 12h2 M5 5l1.5 1.5 M17.5 17.5 19 19 M5 19l1.5-1.5 M17.5 6.5 19 5',
    moon: 'M20 14A8 8 0 0 1 10 4a8.5 8.5 0 1 0 10 10z',
    monitor: 'M3 4h18v12H3z M12 16v4 M8 20h8',
    arrow: 'M5 12h14 M13 6l6 6-6 6',
    globe:
      'M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18 M3 12h18 M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9 M12 3C9.5 5.6 8.2 8.6 8.2 12s1.3 6.4 3.8 9',
  };
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.6"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  style="flex-shrink: 0"
>
  <path d={paths[name] ?? paths.box} />
</svg>
