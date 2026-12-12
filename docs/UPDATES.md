# Launcher updates

Every installed launcher offers to update itself when a new version is published. Publishing is only pushing a tag
(see *Publishing a release* in the [README](../README.md)); there is nothing else to do by hand.

## What the player sees

1. On opening, a window shows the new version, what's new (the release notes) and its size: **Actualizar ahora** or
   **Más tarde**.
2. *Actualizar ahora* downloads the installer with a progress bar, installs it and opens the launcher again on the new
   version. Instances, worlds, accounts and settings live in the data folder and are not touched.
3. *Más tarde* leaves a notice in the sidebar. The launcher asks again the next time it opens.
4. A version published while the launcher is open shows a toast and the sidebar notice, without interrupting.

*Ajustes → Buscar actualizaciones* checks on demand. The launcher does not update while a game is running or an instance
is being prepared, since updating closes it.

| Installed as | Updates itself | How |
| --- | --- | --- |
| Windows installer | Yes | Runs the new installer with a progress bar only (`/P /R /NS`), no administrator prompt |
| macOS `.app` | Yes | Swaps the bundle for the one in the `.dmg` |
| Linux AppImage | Yes | Swaps the file, keeping its permissions |
| Linux `.deb`, development build, loose copy | No | The window offers the download from the website |

The website download is also offered when an update fails. A failed update leaves the current version as it was.

Launchers **0.1.0 and 0.1.1** were released before this existed: they show their own "Nueva versión" notice, which opens
the download in the browser. Those players install the next version by hand once, and it updates itself from then on.

## How it works

```
launcher ── GET /api/releases/latest ──▶ takumilabs.org        which version is the latest
         ── takumi-update.json ────────▶ GitHub release        signed version + SHA-256 of each installer
         ── installer ─────────────────▶ takumilabs.org ─▶ GitHub (the download is counted)
```

- The website decides **which** version is offered. Unpublishing a release in *Admin → Versiones* stops it at once.
- `takumi-update.json` decides **what** can be installed. Its signature covers the version and the hashes, so a
  compromised website or file host cannot install another program or bring back an old version.
- Only final versions are offered; tags with a `-` go to the beta channel, which the launcher does not follow.
- Nothing runs in the background: the check is one request on opening, and another when the window regains focus if 30
  minutes have passed.

Code: `packages/update-engine` (signature, installing), `apps/launcher/src-tauri/src/updates.rs` (check, download),
`apps/launcher/src/lib/updates.js` and `components/UpdateModal.svelte` (interface).

Tauri's own updater is not used: it adds a second HTTP stack to the executable, starts the installer through PowerShell
and does not sign the version number.

## The signing key

- **Public**: `packages/update-engine/update-key.pub`, compiled into the launcher.
- **Private**: created with `node scripts/generate-update-key.mjs <folder outside the repository>`. It must be in two
  places: the `TAKUMI_UPDATE_KEY` secret of the `release` environment on GitHub, and an offline backup.

```bash
gh secret set TAKUMI_UPDATE_KEY --env release < takumi-update-key.pem
```

The release job signs with `scripts/sign-update.mjs`, which refuses a key that does not match `update-key.pub`.

**If the private key is lost**, installed launchers cannot update themselves any more: their players have to download the
next version by hand. **If it leaks**, replace it.

To replace it, run `generate-update-key.mjs` with another folder: the new public key is added to `update-key.pub` next to
the old one. Publish one version signed with the old key, so that launchers learn the new one; then change the secret and
remove the old line. After a leak, do not wait to remove it.

## Testing an update

`cargo test -p update-engine` covers signatures and replacing files (with a real `.dmg` on macOS) and `pnpm test` the
interface. To try the whole path, build two versions with another `productName` and `identifier`, so as not to touch the
installed launcher, and a throwaway key in `TAKUMI_UPDATE_PUBKEY` (read when compiling). Then start the old one with
`TAKUMI_WEB_URL` and `TAKUMI_UPDATE_URL` pointing at a local server.
