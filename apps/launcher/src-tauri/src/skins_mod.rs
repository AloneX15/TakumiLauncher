//! Takumi Skins: the client mod that shows the skins and capes players pick on the Takumi website or in the launcher.
//!
//! Before every launch of an instance with a mod loader the launcher, on a best-effort basis (a failure never stops
//! the game from starting):
//! 1. installs the `takumi_skins` jar that matches the loader and Minecraft version, from the index published with
//!    each release (`takumi-skins.json`), verified by SHA-256;
//! 2. links the premium Minecraft account in use to the Takumi account, so players on online-mode servers see its
//!    skin;
//! 3. asks for a game token, passed to the game in `TAKUMI_SKINS_TOKEN` (with `TAKUMI_WEB_URL`). Without it the mod
//!    does nothing, which is how it only works from Takumi Launcher.
//!
//! API contract: takumi-webpage/docs/launcher-integration.md §8.

use crate::accounts::LaunchAuth;
use crate::launch::LaunchSink;
use crate::session;
use crate::state::{write_atomic, AppState};
use anyhow::{bail, Context};
use download_manager::DownloadJob;
use serde::Deserialize;
use std::path::Path;
use std::time::{Duration, SystemTime};
use types::{Instance, ModLoader};

/// Release index of the mod; `TAKUMI_SKINS_INDEX_URL` overrides it (https only) for testing other builds.
const INDEX_URL: &str = "https://github.com/AloneX15/TakumiSkins/releases/latest/download/takumi-skins.json";
const INDEX_CACHE: &str = "takumi-skins.json";
const JAR_PREFIX: &str = "takumi_skins-";

#[derive(Debug, Clone, Deserialize)]
pub struct Index {
    pub format: u32,
    pub jars: Vec<IndexJar>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IndexJar {
    pub loaders: Vec<String>,
    pub minecraft: Vec<String>,
    pub file: String,
    pub url: String,
    pub sha256: String,
}

/// What the game needs to show Takumi skins.
pub struct GameSkins {
    pub token: String,
    pub web_url: String,
}

fn loader_id(loader: ModLoader) -> Option<&'static str> {
    match loader {
        ModLoader::Fabric => Some("fabric"),
        ModLoader::Quilt => Some("quilt"),
        ModLoader::Forge => Some("forge"),
        ModLoader::NeoForge => Some("neoforge"),
        _ => None,
    }
}

/// The jar for this loader and exact Minecraft version, if the mod supports it.
pub fn pick<'a>(index: &'a Index, loader: ModLoader, minecraft: &str) -> Option<&'a IndexJar> {
    let loader = loader_id(loader)?;
    index
        .jars
        .iter()
        .find(|jar| jar.loaders.iter().any(|l| l == loader) && jar.minecraft.iter().any(|v| v == minecraft))
}

/// A jar entry is only trusted with a plain file name, an https URL and a SHA-256.
fn valid(jar: &IndexJar) -> bool {
    jar.file.starts_with(JAR_PREFIX)
        && jar.file.ends_with(".jar")
        && !jar.file.contains(['/', '\\'])
        && !jar.file.contains("..")
        && jar.url.starts_with("https://")
        && jar.sha256.len() == 64
        && jar.sha256.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The mod's texture cache inside the game folder (`<sha256>.png`, downloaded from the website).
const CACHE_DIR: &str = ".takumi/skins";
/// Images unused for this long are deleted: the website deletes images nobody wears, so the cache would only grow.
/// Same rule as `SkinCache` in the mod, which marks an image as used by updating its modification time.
const CACHE_MAX_UNUSED: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A `.tmp` older than this is a download the game never finished.
const CACHE_MAX_TEMP_AGE: Duration = Duration::from_secs(60 * 60);

fn is_sha_name(name: &str, extension: &str) -> bool {
    name.strip_suffix(extension)
        .is_some_and(|sha| sha.len() == 64 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// Deletes old images and unfinished downloads from the mod's cache. Only files named like cache entries are touched;
/// errors are ignored (the file stays for the next launch). Returns how many files were deleted.
pub fn prune_cache(dir: &Path, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut deleted = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let max_age = if is_sha_name(&name, ".png") {
            CACHE_MAX_UNUSED
        } else if is_sha_name(&name, ".tmp") {
            CACHE_MAX_TEMP_AGE
        } else {
            continue;
        };
        let Ok(meta) = entry.metadata() else { continue };
        let old = meta.is_file()
            && meta
                .modified()
                .ok()
                .and_then(|modified| now.duration_since(modified).ok())
                .is_some_and(|age| age > max_age);
        if old && std::fs::remove_file(entry.path()).is_ok() {
            deleted += 1;
        }
    }
    deleted
}

/// Everything Takumi Skins needs before the game starts. Returns the token for the game, or `None` when the mod
/// cannot run this time (vanilla instance, unsupported version, no Takumi session, website down…).
pub async fn prepare(
    state: &AppState,
    instance: &Instance,
    auth: &LaunchAuth,
    game_dir: &Path,
    sink: &dyn LaunchSink,
) -> Option<GameSkins> {
    // First, for every instance: also those the mod no longer runs in (vanilla now, unsupported version).
    let pruned = prune_cache(&game_dir.join(CACHE_DIR), SystemTime::now());
    if pruned > 0 {
        tracing::info!("caché de Takumi Skins: {pruned} imágenes sin usar borradas");
    }
    if !instance.uses_takumi_skins() {
        // The player said no: take out a jar installed before, so the choice is respected.
        remove_jars(&game_dir.join("mods"), None);
        return None;
    }
    loader_id(instance.mod_loader)?;
    match install(state, instance, game_dir).await {
        Ok(Some(file)) => tracing::info!("Takumi Skins instalado: {file}"),
        Ok(None) => {
            tracing::info!(
                "Takumi Skins no está disponible para {} {}",
                instance.minecraft_version,
                loader_id(instance.mod_loader)?
            );
            return None;
        }
        Err(error) => {
            tracing::warn!("no se pudo instalar Takumi Skins: {error:#}");
            sink.log(
                types::t!(
                    "[Takumi] No se pudo instalar Takumi Skins: esta vez no se verán las skins de Takumi.",
                    "[Takumi] Couldn't install Takumi Skins: Takumi skins won't show this time."
                )
                .into(),
            );
            return None;
        }
    }
    let api = session::api_token(state).ok()?;
    if auth.user_type == "msa" {
        if let Err(error) = link_premium(state, &api, &auth.access_token).await {
            tracing::warn!("no se pudo vincular la cuenta premium para las skins: {error:#}");
        }
    }
    match game_token(state, &api).await {
        Ok(token) => Some(GameSkins {
            token,
            web_url: session::web_url(),
        }),
        Err(error) => {
            tracing::warn!("sin token de Takumi Skins: {error:#}");
            None
        }
    }
}

/// Puts the right jar in `mods/` (downloading it again if it changed) and removes other versions of it. Returns the
/// installed file name, or `None` when there is no build for this loader and version.
async fn install(state: &AppState, instance: &Instance, game_dir: &Path) -> anyhow::Result<Option<String>> {
    let index = load_index(state).await?;
    let Some(jar) = pick(&index, instance.mod_loader, &instance.minecraft_version) else {
        return Ok(None);
    };
    if !valid(jar) {
        bail!(types::t!(
            "El índice de Takumi Skins tiene una entrada no válida ({f}).",
            "The Takumi Skins index has an invalid entry ({f}).",
            f = jar.file
        ));
    }
    let mods = game_dir.join("mods");
    std::fs::create_dir_all(&mods).with_context(|| format!("no se pudo crear {}", mods.display()))?;
    // verify_existing: a jar with another hash (old version, modified file) is downloaded again.
    let job = DownloadJob::new(&jar.url, mods.join(&jar.file))
        .sha256(jar.sha256.clone())
        .verify_existing(true);
    state.downloader.download(&job).await?;
    remove_jars(&mods, Some(&jar.file));
    Ok(Some(jar.file.clone()))
}

/// Removes every `takumi_skins-*.jar` from `mods` except `keep`.
fn remove_jars(mods: &Path, keep: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(mods) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(JAR_PREFIX) && name.ends_with(".jar") && Some(name.as_str()) != keep {
            if let Err(error) = std::fs::remove_file(entry.path()) {
                tracing::warn!("no se pudo quitar {name}: {error}");
            }
        }
    }
}

/// Whether Takumi Skins has a build for this loader and Minecraft version (`None`: the index cannot be read now).
/// The new-instance dialog uses it to explain why the recommendation does not apply.
#[tauri::command]
pub async fn takumi_skins_support(
    state: crate::commands::AppStateRef<'_>,
    loader: ModLoader,
    version: String,
) -> crate::commands::CmdResult<Option<bool>> {
    if loader_id(loader).is_none() {
        return Ok(Some(false));
    }
    Ok(load_index(&state)
        .await
        .ok()
        .map(|index| pick(&index, loader, &version).is_some()))
}

fn index_url() -> String {
    std::env::var("TAKUMI_SKINS_INDEX_URL")
        .ok()
        .map(|url| url.trim().to_string())
        .filter(|url| url.starts_with("https://"))
        .unwrap_or_else(|| INDEX_URL.to_string())
}

/// The latest index, or the last one downloaded when GitHub cannot be reached.
async fn load_index(state: &AppState) -> anyhow::Result<Index> {
    let cache = state.root.join(INDEX_CACHE);
    let fetched = async {
        let response = state
            .http()
            .get(index_url())
            .timeout(session::TIMEOUT)
            .send()
            .await?
            .error_for_status()?;
        let bytes = response.bytes().await?;
        let index: Index = serde_json::from_slice(&bytes)?;
        anyhow::Ok((index, bytes))
    }
    .await;
    match fetched {
        Ok((index, bytes)) if index.format == 1 => {
            if let Err(error) = write_atomic(&cache, &bytes) {
                tracing::debug!("no se pudo guardar el índice de Takumi Skins: {error}");
            }
            Ok(index)
        }
        Ok(_) => bail!(types::t!(
            "Formato de índice de Takumi Skins no soportado.",
            "Unsupported Takumi Skins index format."
        )),
        Err(error) => {
            let text = std::fs::read(&cache).map_err(|_| {
                error.context(types::t!(
                    "No se pudo descargar el índice de Takumi Skins.",
                    "Couldn't download the Takumi Skins index."
                ))
            })?;
            Ok(serde_json::from_slice(&text)?)
        }
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    token: String,
}

/// `POST /api/launcher/skins-token`: a 7-day token tied to this launcher session.
async fn game_token(state: &AppState, api: &str) -> anyhow::Result<String> {
    let response = state
        .http()
        .post(session::endpoint("/api/launcher/skins-token"))
        .bearer_auth(api)
        .timeout(session::TIMEOUT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(session::api_error(response).await);
    }
    let token = response.json::<TokenResponse>().await?.token;
    if !token.starts_with("sktk_") || token.len() > 100 {
        bail!(types::t!(
            "La web devolvió un token de skins no válido.",
            "The website returned an invalid skins token."
        ));
    }
    Ok(token)
}

/// `POST /api/launcher/minecraft-accounts`: the website checks the Minecraft token with Mojang and links the profile.
async fn link_premium(state: &AppState, api: &str, minecraft_token: &str) -> anyhow::Result<()> {
    let response = state
        .http()
        .post(session::endpoint("/api/launcher/minecraft-accounts"))
        .bearer_auth(api)
        .json(&serde_json::json!({ "access_token": minecraft_token }))
        .timeout(session::TIMEOUT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(session::api_error(response).await);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jar(loaders: &[&str], minecraft: &[&str], file: &str) -> IndexJar {
        IndexJar {
            loaders: loaders.iter().map(|s| s.to_string()).collect(),
            minecraft: minecraft.iter().map(|s| s.to_string()).collect(),
            file: file.to_string(),
            url: format!("https://github.com/AloneX15/TakumiSkins/releases/download/v0.1.0/{file}"),
            sha256: "a".repeat(64),
        }
    }

    fn index() -> Index {
        Index {
            format: 1,
            jars: vec![
                jar(
                    &["fabric", "quilt"],
                    &["26.1", "26.1.1", "26.1.2"],
                    "takumi_skins-fabric-0.1.0+mc26.1.2.jar",
                ),
                jar(&["forge"], &["26.1.2"], "takumi_skins-forge-0.1.0+mc26.1.2.jar"),
                jar(&["neoforge"], &["1.21.1"], "takumi_skins-neoforge-0.1.0+mc1.21.1.jar"),
            ],
        }
    }

    #[test]
    fn picks_by_loader_and_exact_version() {
        let index = index();
        assert_eq!(
            pick(&index, ModLoader::Fabric, "26.1.1").unwrap().file,
            "takumi_skins-fabric-0.1.0+mc26.1.2.jar"
        );
        assert_eq!(
            pick(&index, ModLoader::Quilt, "26.1").unwrap().file,
            "takumi_skins-fabric-0.1.0+mc26.1.2.jar"
        );
        assert_eq!(
            pick(&index, ModLoader::Forge, "26.1.2").unwrap().file,
            "takumi_skins-forge-0.1.0+mc26.1.2.jar"
        );
        assert!(pick(&index, ModLoader::Forge, "26.1.1").is_none());
        assert!(pick(&index, ModLoader::NeoForge, "1.21").is_none());
        assert!(pick(&index, ModLoader::Vanilla, "26.1.2").is_none());
    }

    #[test]
    fn rejects_unsafe_entries() {
        assert!(valid(&jar(
            &["fabric"],
            &["26.3"],
            "takumi_skins-fabric-0.1.0+mc26.3.jar"
        )));
        assert!(!valid(&jar(&["fabric"], &["26.3"], "../evil.jar")));
        assert!(!valid(&jar(&["fabric"], &["26.3"], "takumi_skins-..\\evil.jar")));
        assert!(!valid(&jar(&["fabric"], &["26.3"], "other-mod.jar")));
        let mut http = jar(&["fabric"], &["26.3"], "takumi_skins-fabric.jar");
        http.url = "http://example.com/x.jar".into();
        assert!(!valid(&http));
        let mut bad_hash = jar(&["fabric"], &["26.3"], "takumi_skins-fabric.jar");
        bad_hash.sha256 = "zz".into();
        assert!(!valid(&bad_hash));
    }

    #[test]
    fn takumi_skins_is_on_unless_the_player_said_no() {
        // Instances saved before the option existed have no field: they keep getting the mod.
        let old: types::InstanceSettings = serde_json::from_str(r#"{"memory_mb":4096}"#).unwrap();
        assert_eq!(old.takumi_skins, None);
        let off = types::InstanceSettings {
            takumi_skins: Some(false),
            ..Default::default()
        };
        let json = serde_json::to_string(&off).unwrap();
        assert!(json.contains(r#""takumi_skins":false"#));
        assert_eq!(serde_json::from_str::<types::InstanceSettings>(&json).unwrap(), off);
        assert!(!serde_json::to_string(&types::InstanceSettings::default())
            .unwrap()
            .contains("takumi_skins"));
    }

    #[test]
    fn turning_skins_off_removes_only_its_jars() {
        let mods = std::env::temp_dir().join(format!("takumi-skins-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&mods);
        std::fs::create_dir_all(&mods).unwrap();
        for name in [
            "takumi_skins-fabric-0.1.0+mc26.3.jar",
            "takumi_skins-fabric-0.0.9+mc26.3.jar",
            "sodium.jar",
            "takumi_gate-fabric-0.1.0+mc26.3.jar",
        ] {
            std::fs::write(mods.join(name), b"x").unwrap();
        }
        remove_jars(&mods, Some("takumi_skins-fabric-0.1.0+mc26.3.jar"));
        assert!(mods.join("takumi_skins-fabric-0.1.0+mc26.3.jar").exists());
        assert!(!mods.join("takumi_skins-fabric-0.0.9+mc26.3.jar").exists());
        remove_jars(&mods, None);
        assert!(!mods.join("takumi_skins-fabric-0.1.0+mc26.3.jar").exists());
        assert!(mods.join("sodium.jar").exists() && mods.join("takumi_gate-fabric-0.1.0+mc26.3.jar").exists());
        std::fs::remove_dir_all(&mods).unwrap();
    }

    #[test]
    fn prunes_only_old_cache_entries() {
        let dir = std::env::temp_dir().join(format!("takumi-skins-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b".repeat(64) + ".png")).unwrap(); // a folder, never deleted
        let png = dir.join("a".repeat(64) + ".png");
        let tmp = dir.join("c".repeat(64) + ".tmp");
        let others = [
            dir.join("mi-skin.png"),
            dir.join("D".repeat(64) + ".png"),
            dir.join("notas.txt"),
        ];
        for file in [&png, &tmp].into_iter().chain(others.iter()) {
            std::fs::write(file, b"x").unwrap();
        }
        let now = SystemTime::now();

        assert_eq!(prune_cache(&dir, now), 0, "recent files stay");
        assert_eq!(
            prune_cache(&dir, now + Duration::from_secs(2 * 60 * 60)),
            1,
            "the unfinished download goes"
        );
        assert!(!tmp.exists() && png.exists());
        assert_eq!(
            prune_cache(&dir, now + CACHE_MAX_UNUSED + Duration::from_secs(60)),
            1,
            "unused image goes"
        );
        assert!(!png.exists());
        assert!(
            others.iter().all(|file| file.exists()),
            "files that are not cache entries are never touched"
        );
        assert_eq!(prune_cache(&dir.join("no-existe"), now), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
