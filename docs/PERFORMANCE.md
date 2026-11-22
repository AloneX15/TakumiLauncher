# Performance: memory and startup

Measured on 2026-11-22, Windows 11, WebView2 157, release build. "Memory" is the private working set
of the whole process tree (the "Memory" column of Task Manager), median of 2–3 runs, after 20–40 s idle.

| Launcher | Window | Idle | Minimized | While playing |
| --- | --- | --- | --- | --- |
| **TakumiLauncher (now)** | 0.23 s (UI usable ~0.6 s) | **100 MB** | **25 MB** | **4 MB** |
| TakumiLauncher (before this change) | 0.24 s | 100 MB | 98 MB | ~100 MB |
| Modrinth App (Tauri) | 0.25 s | 257 MB | – | – |
| TLauncher (Java) | 0.96 s (splash) | 340 MB | – | – |

The official Minecraft Launcher was not installed on the test machine; the script can measure it too.

## What keeps it light

- **Minimized = suspended** (`apps/launcher/src-tauri/src/memory.rs`): when the window is minimized the
  WebView is hidden and suspended (`ICoreWebView2_3::TrySuspend`) and the working set of the launcher and
  its WebView2 processes is handed back to Windows. Restoring resumes it and the UI fetches what it
  missed (`launcher-resumed`).
- **Minimize while playing** (setting `minimize_on_launch`, on by default, "Minimizar el launcher al
  jugar" in Ajustes): the launcher minimizes when the game starts and comes back when the last game
  closes.
- **Console in Rust** (`game_logs.rs`): game output is kept on the Rust side (3000 lines per instance,
  numbered) and not sent to a suspended UI; `get_logs` returns it when the window comes back.
- The connection indicator (Takumi logo in colour/grey) has no timer of its own: it reuses the private-
  instance refresh that already talks to the website.
- Interface languages use a ~1 KB in-house module; only the active language's dictionary is loaded
  ([I18N.md](I18N.md)). Measured after adding it: 106 MB idle / 26 MB minimized (unchanged within noise).
- No endless idle animations (they keep the GPU process drawing), the click-sound `AudioContext` is
  closed 4 s after the last sound (it keeps a WebView2 audio process alive), the 3D skin viewer is
  lazy-loaded and its WebGL context released when leaving Skins.

## Tried and rejected

WebView2 flags (`--disable-features=SpareRendererForSitePerProcess,…`, `--renderer-process-limit=1`,
`--disable-background-networking`, `--js-flags=--lite-mode`) made no measurable difference.
`--disable-gpu` saves ~13 MB but moves all drawing (and the 3D skin viewer) to the CPU: not worth it.
~100 MB while visible is the floor of WebView2 itself (browser, GPU, renderer, network processes).

## Game optimization (no mods)

The launcher tunes how Minecraft starts, from what it reads of the PC **at the moment "Jugar" is pressed**
(nothing is read at start-up or kept in memory): `system_info.rs` (RAM, CPUs, GPUs via DXGI), `tuning.rs`
(memory rules, unit-tested), `gpu_preference.rs`.

- **Automatic memory** (Ajustes › Java y rendimiento, default; "Manual" keeps the slider). Vanilla gets 4 GB
  on PCs with 16 GB or more, 3 GB on 8 GB, 2 GB below; modded instances 2 GB + ~48 MB per mod if that is
  more, up to 10 GB. Never above what the PC can spare (`min(total − 2/3/4 GB, 60 %)`). If free memory is
  short at launch, less is committed up front (`-Xms`) so Windows doesn't start paging. A per-instance value
  or a manual setting still wins. Settings files from before keep a manually chosen value as "Manual".
- **Dedicated GPU on hybrid PCs** (laptops with integrated + dedicated graphics): the launcher sets the
  Windows per-app preference for its own Java runtimes (never for a Java the user chose). Not verified on
  real hybrid hardware yet (the test PC has a single GTX 1660 SUPER); the registry write/remove is tested.
- The console's first line says what was chosen, e.g. `[Launcher] Memoria para el juego: 4 GB (automática ·
  32 GB de RAM)`.

Measured with `bench_gc` (vanilla 26.3, 32 GB PC, time from Java start to the menu, then 30 s at the menu,
3 runs each):

| JVM setting | Boot to menu | GC pauses | Total pause time |
| --- | --- | --- | --- |
| 4 GB heap (G1, tuned) — **chosen** | ~10.8–12.1 s | 13 | ~100 ms |
| 3 GB heap (G1, tuned) | ~12.3–13.3 s | 16 | ~170 ms |
| ZGC | ~12.8–13.2 s | not comparable (concurrent) | — |
| Class-data cache (AppCDS) | same as without | 13 | ~100 ms |

Rejected after measuring: **AppCDS** — Minecraft ends the JVM abruptly, so the archive is never written
and there is no gain; **ZGC** — no faster boot and more memory. FPS can't be measured automatically (it
needs a world and a player), so the benchmark measures boot time and garbage-collection pauses.

```powershell
$env:TAKUMI_BENCH_TEMP = 'vanilla:26.3'   # or fabric:26.3:0.20.1 — a throwaway instance, deleted afterwards
$env:TAKUMI_BENCH_VARIANTS = 'auto=;fixed4g=-Xmx4096M -Xms2048M;zgc=-XX:+UseZGC'
cargo test -p takumi-launcher bench_gc -- --ignored --nocapture
```

## Reproduce

```powershell
# Idle + minimized, 3 runs. Use a separate WebView2 data folder if a launcher is already open.
./scripts/bench-launchers.ps1 -Exe C:\RustTarget\release\TakumiLauncher.exe -Label Takumi -Runs 3 -Minimize `
  -Env @{ WEBVIEW2_USER_DATA_FOLDER = "$env:TEMP\takumi-bench-wv2" }
./scripts/bench-launchers.ps1 -Exe "$env:APPDATA\.minecraft\TLauncher.exe" -Label TLauncher -Runs 2 -IdleSeconds 40
./scripts/bench-launchers.ps1 -Exe "$env:LOCALAPPDATA\Modrinth App\Modrinth App.exe" -Label Modrinth -Runs 2
# A launcher that is already open:
./scripts/bench-launchers.ps1 -AttachPid <pid> -Label "Takumi (open)"
```

The script closes only the processes it started.
