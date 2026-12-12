//! Launcher updates: finding a newer release, downloading it and replacing this copy (docs/UPDATES.md).
//!
//! The website decides which version is the latest (`GET /api/releases/latest`), so unpublishing a bad release
//! there stops it at once. What gets installed is decided by the release's signed `takumi-update.json`
//! ([`update_engine`]). When this copy cannot replace itself (a `.deb`, a development build, a release without
//! that file) the interface offers the download from the website instead.
//!
//! Event emitted: `update-progress` ([`DownloadProgress`]).

use crate::commands::{fail, AppStateRef, CmdResult};
use crate::session::{endpoint, is_secure_web_url, unreachable, TIMEOUT};
use crate::state::AppState;
use anyhow::{anyhow, bail, Context};
use download_manager::reqwest::StatusCode;
use download_manager::{DownloadJob, DownloadProgress};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};
use update_engine::{Installation, ReleaseFile};

/// Where every release keeps its `takumi-update.json`; `TAKUMI_UPDATE_URL` points tests somewhere else (the
/// signature is checked all the same).
const RELEASES_URL: &str = "https://github.com/AloneX15/TakumiLauncher/releases/download";
const FOLDER: &str = "updates";

static INSTALLING: AtomicBool = AtomicBool::new(false);

/// What the update window shows.
#[derive(Debug, Serialize)]
pub struct LauncherUpdate {
    version: String,
    notes: String,
    /// The download for this system, to open in the browser (see `Latest::browser_url`).
    download_url: String,
    /// Whether `install_launcher_update` can do it from here, and how much it downloads.
    installable: bool,
    size: Option<u64>,
}

/// A newer version whose signature has been checked, ready to download.
#[derive(Debug, Clone)]
pub struct ReadyUpdate {
    version: String,
    url: String,
    file: ReleaseFile,
    installation: Installation,
}

/// `GET /api/releases/latest`.
#[derive(Debug, Deserialize)]
struct Latest {
    version: String,
    notes: String,
    /// The Windows installer.
    download_url: String,
    page_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    platform: String,
    #[serde(default)]
    kind: String,
    download_url: String,
}

impl Latest {
    /// What the browser opens: the installer on Windows, the `.dmg` on macOS and the downloads page on Linux
    /// (AppImage or .deb, the user knows which one they use) and for anything without its own file.
    fn browser_url(&self, os: &str) -> &str {
        match os {
            "windows" => &self.download_url,
            "macos" => self.asset_url("macos", "dmg").unwrap_or(&self.page_url),
            _ => &self.page_url,
        }
    }

    fn asset_url(&self, platform: &str, kind: &str) -> Option<&str> {
        self.assets
            .iter()
            .find(|asset| asset.platform == platform && asset.kind == kind)
            .map(|asset| asset.download_url.as_str())
    }
}

/// The latest published release when it is newer than this build. It is an error not to know (offline, server
/// trouble); the automatic checks ignore it.
#[tauri::command]
pub async fn check_launcher_update(state: AppStateRef<'_>) -> CmdResult<Option<LauncherUpdate>> {
    check(&state, env!("CARGO_PKG_VERSION"), Installation::current())
        .await
        .map_err(fail)
}

async fn check(
    state: &AppState,
    current: &str,
    installation: Option<Installation>,
) -> anyhow::Result<Option<LauncherUpdate>> {
    let response = state
        .http()
        .get(endpoint("/api/releases/latest"))
        .timeout(TIMEOUT)
        .send()
        .await
        .context(unreachable())?;
    let latest: Option<Latest> = if response.status() == StatusCode::NOT_FOUND {
        None
    } else if response.status().is_success() {
        Some(response.json().await.context(types::t!(
            "Respuesta del servidor no válida.",
            "Invalid server response."
        ))?)
    } else {
        return Err(crate::session::api_error(response).await);
    };

    let Some(latest) = latest.filter(|latest| is_newer(&latest.version, current)) else {
        // Up to date: the installer that brought this version is no longer needed.
        if !INSTALLING.load(Ordering::SeqCst) {
            let _ = std::fs::remove_dir_all(state.root.join(FOLDER));
        }
        *state.update.lock().unwrap() = None;
        return Ok(None);
    };
    let ready = match installation {
        Some(installation) => match signed_file(state, &latest, installation).await {
            Ok(ready) => Some(ready),
            Err(error) => {
                tracing::warn!("{} solo se puede descargar desde la web: {error:#}", latest.version);
                None
            }
        },
        None => None,
    };
    let update = LauncherUpdate {
        download_url: latest.browser_url(std::env::consts::OS).to_string(),
        installable: ready.is_some(),
        size: ready.as_ref().map(|ready| ready.file.size),
        version: latest.version,
        notes: latest.notes,
    };
    *state.update.lock().unwrap() = ready;
    Ok(Some(update))
}

/// The installer of `latest` for this copy of the launcher, from the release's signed file list.
async fn signed_file(state: &AppState, latest: &Latest, installation: Installation) -> anyhow::Result<ReadyUpdate> {
    if !update_engine::is_version(&latest.version) {
        bail!("versión no válida: {}", latest.version);
    }
    let base = std::env::var("TAKUMI_UPDATE_URL")
        .ok()
        .filter(|url| is_secure_web_url(url))
        .unwrap_or_else(|| RELEASES_URL.to_string());
    let response = state
        .http()
        .get(format!("{base}/v{}/takumi-update.json", latest.version))
        .timeout(TIMEOUT)
        .send()
        .await?
        .error_for_status()?;
    let release = update_engine::verify_and_parse(&response.text().await?)?;
    // The signature also covers the version, so an old release cannot be served as a new one.
    if release.version != latest.version {
        bail!("el archivo firmado es de la versión {}", release.version);
    }
    let file = release
        .file_for(&installation)
        .with_context(|| format!("sin instalador «{}»", installation.kind()))?
        .clone();
    // Through the website, so the download is counted; its content is pinned by the signed hash.
    let url = match &installation {
        Installation::Setup => latest.download_url.as_str(),
        other => latest
            .asset_url(other.platform(), other.kind())
            .with_context(|| format!("la web no ofrece «{}»", other.kind()))?,
    };
    Ok(ReadyUpdate {
        version: release.version,
        url: url.to_string(),
        file,
        installation,
    })
}

/// Downloads the update found by `check_launcher_update`, installs it and restarts the launcher. Only returns
/// when something fails, with the current version untouched.
#[tauri::command]
pub async fn install_launcher_update(app: AppHandle, state: AppStateRef<'_>) -> CmdResult<()> {
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let result = install(&app, &state).await;
    INSTALLING.store(false, Ordering::SeqCst);
    result.map_err(fail)?;

    tracing::info!("actualización en marcha: cerrando el launcher");
    if cfg!(windows) {
        // The installer opens the new version.
        app.exit(0);
    } else {
        app.restart();
    }
    Ok(())
}

async fn install(app: &AppHandle, state: &AppState) -> anyhow::Result<()> {
    let update = state.update.lock().unwrap().clone();
    let update = update.ok_or_else(|| {
        anyhow!(types::t!(
            "No hay ninguna actualización preparada.",
            "There is no update ready."
        ))
    })?;
    ensure_idle(state)?;
    let installer = download(state, &update, |progress| {
        let _ = app.emit_all("update-progress", progress);
    })
    .await?;
    ensure_idle(state)?;
    tokio::task::spawn_blocking(move || update.installation.install(&installer)).await??;
    Ok(())
}

/// Fetches the installer, or reuses one downloaded before, and checks it against the signed hash.
async fn download<F>(state: &AppState, update: &ReadyUpdate, on_progress: F) -> anyhow::Result<PathBuf>
where
    F: Fn(DownloadProgress) + Send + Sync,
{
    let installer = state
        .root
        .join(FOLDER)
        .join(update.installation.installer_name(&update.version));
    let job = DownloadJob::new(&update.url, &installer)
        .sha256(&update.file.sha256)
        .size(Some(update.file.size))
        .verify_existing(true);
    state.downloader.download_all(vec![job], on_progress).await?;
    Ok(installer)
}

/// Updating closes the launcher, which would cut off a running game or a download in progress.
fn ensure_idle(state: &AppState) -> anyhow::Result<()> {
    if state.running.lock().unwrap().is_empty() {
        return Ok(());
    }
    bail!(types::t!(
        "Cierra el juego antes de actualizar el launcher.",
        "Close the game before updating the launcher."
    ))
}

/// Semver-style "a > b" (pre-releases sort before their release).
fn is_newer(a: &str, b: &str) -> bool {
    parse_version(a) > parse_version(b)
}

fn parse_version(value: &str) -> ([u64; 3], (bool, Vec<PreField>)) {
    let value = value.trim().trim_start_matches('v');
    let (core, pre) = value.split_once('-').unwrap_or((value, ""));
    let mut numbers = [0; 3];
    for (slot, part) in numbers.iter_mut().zip(core.split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    // `true` for a final release so it sorts after any pre-release of the same core.
    let fields = pre.split('.').filter(|p| !p.is_empty()).map(PreField::parse).collect();
    (numbers, (pre.is_empty(), fields))
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PreField {
    Number(u64),
    Text(String),
}

impl PreField {
    fn parse(part: &str) -> Self {
        part.parse()
            .map(Self::Number)
            .unwrap_or_else(|_| Self::Text(part.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ordering() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("v1.0.0", "0.9.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta.1", "0.1.0"));
        assert!(is_newer("0.1.0", "0.1.0-beta.1"));
        assert!(is_newer("0.1.0-beta.10", "0.1.0-beta.2"));
    }

    const LATEST: &str = r#"{"version":"1.2.3","notes":"","download_url":"https://w/setup","page_url":"https://w/descargas",
        "sha256":"x","file_size":1,"assets":[
          {"platform":"windows","kind":"setup","download_url":"https://w/setup","file_name":"a","file_size":1,"sha256":"x"},
          {"platform":"macos","kind":"dmg","download_url":"https://w/dmg"},
          {"platform":"linux","kind":"appimage","download_url":"https://w/appimage"},
          {"platform":"linux","kind":"deb","download_url":"https://w/deb"}]}"#;

    #[test]
    fn browser_link_for_each_system() {
        let latest: Latest = serde_json::from_str(LATEST).unwrap();
        assert_eq!(latest.browser_url("windows"), "https://w/setup");
        assert_eq!(latest.browser_url("macos"), "https://w/dmg");
        // AppImage or .deb: the user picks on the downloads page.
        assert_eq!(latest.browser_url("linux"), "https://w/descargas");
        assert_eq!(latest.asset_url("linux", "appimage"), Some("https://w/appimage"));
        // A release without a macOS file.
        let old = r#"{"version":"0.1.0","notes":"","download_url":"https://w/setup","page_url":"https://w/descargas"}"#;
        let old: Latest = serde_json::from_str(old).unwrap();
        assert_eq!(old.browser_url("macos"), "https://w/descargas");
        assert_eq!(old.browser_url("windows"), "https://w/setup");
    }
}
