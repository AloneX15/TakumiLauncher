//! Tauri commands invoked by the frontend.
//!
//! Events emitted: `launch-status`, `launch-log`, `launch-exit`,
//! `auth-verifying`, `auth-done` and `auth-error`.

use crate::accounts::{self, Account, Accounts};
use crate::install;
use crate::launch::{self, LaunchSink};
use crate::login_page;
use crate::memory;
use crate::settings::{Settings, MIN_MEMORY_MB};
use crate::state::AppState;
use auth_system::{AuthResult, DeviceCode, MicrosoftAuth, MinecraftSession};
use download_manager::DownloadProgress;
use instance_manager::NewInstance;
use minecraft_resolver::LoaderVersion;
use serde::Serialize;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tokio::sync::oneshot;
use types::{Instance, InstanceSettings, ModLoader};
use uuid::Uuid;

pub type CmdResult<T> = Result<T, String>;
pub type AppStateRef<'a> = State<'a, Arc<AppState>>;

/// Flatten any error (including its causes) into a message for the UI.
pub fn fail(error: impl std::fmt::Display) -> String {
    format!("{error:#}")
}

// ---------------------------------------------------------------- app

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    data_dir: String,
    /// Takumi website (registration, downloads, news).
    web_url: String,
}

#[tauri::command]
pub fn get_app_info(state: AppStateRef<'_>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        data_dir: state.root.to_string_lossy().into_owned(),
        web_url: crate::session::web_url(),
    }
}

#[tauri::command]
pub fn open_data_folder(state: AppStateRef<'_>) -> CmdResult<()> {
    open_in_file_manager(&state.root)
}

fn open_in_file_manager(path: &Path) -> CmdResult<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(path)
        .spawn()
        .map(drop)
        .map_err(fail)
}

// ----------------------------------------------------------- versions

#[derive(Serialize)]
pub struct VersionSummary {
    id: String,
    kind: String,
    release_time: String,
}

#[derive(Serialize)]
pub struct VersionList {
    latest_release: String,
    versions: Vec<VersionSummary>,
}

#[tauri::command]
pub async fn get_versions(state: AppStateRef<'_>) -> CmdResult<VersionList> {
    let manifest = state.version_manifest().await.map_err(fail)?;
    Ok(VersionList {
        latest_release: manifest.latest.release,
        versions: manifest
            .versions
            .into_iter()
            .map(|v| VersionSummary {
                id: v.id,
                kind: v.kind,
                release_time: v.release_time,
            })
            .collect(),
    })
}

#[tauri::command]
pub async fn get_loader_versions(
    state: AppStateRef<'_>,
    loader: ModLoader,
    version: String,
) -> CmdResult<Vec<LoaderVersion>> {
    install::loader_versions(&state, loader, &version).await.map_err(fail)
}

// ---------------------------------------------------------- instances

#[tauri::command]
pub fn list_instances(state: AppStateRef<'_>) -> CmdResult<Vec<Instance>> {
    state.instances.list().map_err(fail)
}

#[tauri::command]
pub async fn create_instance(
    state: AppStateRef<'_>,
    name: String,
    version: String,
    loader: ModLoader,
    loader_version: Option<String>,
    takumi_skins: Option<bool>,
) -> CmdResult<Instance> {
    let manifest = state.version_manifest().await.map_err(fail)?;
    manifest.find(&version).map_err(fail)?;

    let mod_loader_version = if loader == ModLoader::Vanilla {
        None
    } else {
        let available = install::loader_versions(&state, loader, &version).await.map_err(fail)?;
        let chosen = match loader_version {
            Some(wanted) => available.iter().find(|v| v.version == wanted),
            None => install::default_loader_version(&available),
        };
        let chosen = chosen.ok_or_else(|| {
            types::t!(
                "{loader} no está disponible para Minecraft {version}.",
                "{loader} is not available for Minecraft {version}.",
                loader = loader,
                version = version
            )
        })?;
        Some(chosen.version.clone())
    };

    let mut instance = state
        .instances
        .create(NewInstance {
            name,
            minecraft_version: version,
            mod_loader: loader,
            mod_loader_version,
        })
        .map_err(fail)?;
    // Recommended (and the default); only a "no" the player confirmed is stored.
    if takumi_skins == Some(false) {
        instance.settings.takumi_skins = Some(false);
        state.instances.save(&mut instance).map_err(fail)?;
    }
    Ok(instance)
}

/// Update the editable parts of an instance: its name and settings.
#[tauri::command]
pub fn update_instance(
    state: AppStateRef<'_>,
    id: Uuid,
    name: String,
    settings: InstanceSettings,
) -> CmdResult<Instance> {
    if settings.width.is_some() != settings.height.is_some() {
        return Err(types::t!(
            "Indica el ancho y el alto de la ventana, o ninguno.",
            "Set both the window width and height, or neither."
        )
        .into());
    }
    if settings.memory_mb.is_some_and(|memory| memory < MIN_MEMORY_MB) {
        return Err(types::t!(
            "La memoria mínima es de {mb} MB.",
            "The minimum memory is {mb} MB.",
            mb = MIN_MEMORY_MB
        ));
    }
    let clean = |value: Option<String>| value.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());

    let mut instance = state.instances.get(id).map_err(fail)?;
    instance.name = name;
    instance.settings = InstanceSettings {
        java_path: clean(settings.java_path),
        jvm_args: clean(settings.jvm_args),
        // Only "off" is stored, so the recommended default keeps applying.
        takumi_skins: settings.takumi_skins.filter(|on| !on),
        ..settings
    };
    state.instances.save(&mut instance).map_err(fail)?;
    Ok(instance)
}

#[tauri::command]
pub fn delete_instance(state: AppStateRef<'_>, id: Uuid) -> CmdResult<()> {
    if state.running.lock().unwrap().contains_key(&id) {
        return Err(types::t!(
            "Detén el juego antes de eliminar la instancia.",
            "Stop the game before deleting the instance."
        )
        .into());
    }
    state.instances.delete(id).map_err(fail)
}

#[tauri::command]
pub fn open_instance_folder(state: AppStateRef<'_>, id: Uuid) -> CmdResult<()> {
    if state.instances.get(id).is_ok_and(|instance| instance.managed.is_some()) {
        return Err(types::t!(
            "Las instancias privadas no tienen carpeta accesible desde el launcher.",
            "Private instances have no folder you can open from the launcher."
        )
        .into());
    }
    let dir = state.instances.game_dir(id);
    if !dir.is_dir() {
        return Err(types::t!(
            "La carpeta de la instancia no existe.",
            "The instance folder doesn't exist."
        )
        .into());
    }
    open_in_file_manager(&dir)
}

// ----------------------------------------------------------- accounts

#[tauri::command]
pub fn list_accounts(state: AppStateRef<'_>) -> Accounts {
    accounts::current(&state)
}

#[tauri::command]
pub fn remove_account(state: AppStateRef<'_>, id: String) -> CmdResult<Accounts> {
    accounts::remove_account(&state, &id).map_err(fail)
}

#[tauri::command]
pub fn set_active_account(state: AppStateRef<'_>, id: String) -> CmdResult<Accounts> {
    accounts::set_active(&state, &id).map_err(fail)
}

/// Start the Microsoft sign-in in the player's browser. Returns the Microsoft
/// page to open; `auth-verifying` follows when the player comes back from it,
/// and then `auth-done` or `auth-error`.
#[tauri::command]
pub async fn start_microsoft_login(app: AppHandle, state: AppStateRef<'_>) -> CmdResult<String> {
    let auth = microsoft_auth(&state)?;
    let login = auth.start_browser_flow().await.map_err(fail)?;
    let url = login.url.clone();

    let task_state = state.inner().clone();
    let task = tauri::async_runtime::spawn(async move {
        let back = match login.wait().await {
            Ok(back) => back,
            Err(error) => {
                let _ = finish_login(&app, &task_state, Err(error));
                return;
            }
        };
        let _ = app.emit_all("auth-verifying", ());
        let (result, tab) = auth.complete_browser_flow(back).await;
        let result = finish_login(&app, &task_state, result);
        tab.show(&login_page::render(
            result.as_ref().map(|account| account.username.as_str()),
        ))
        .await;
        memory::bring_to_front(&app);
    });
    replace_login_task(&state, task);
    Ok(url)
}

/// Same sign-in with a code typed on Microsoft's page, on this or another
/// device: for players whose browser cannot come back to the launcher.
#[tauri::command]
pub async fn start_microsoft_code_login(app: AppHandle, state: AppStateRef<'_>) -> CmdResult<DeviceCode> {
    let auth = microsoft_auth(&state)?;
    let code = auth.start_device_flow().await.map_err(fail)?;

    let task_state = state.inner().clone();
    let pending = code.clone();
    let task = tauri::async_runtime::spawn(async move {
        let result = auth.complete_device_flow(&pending).await;
        let _ = finish_login(&app, &task_state, result);
        memory::bring_to_front(&app);
    });
    replace_login_task(&state, task);
    Ok(code)
}

fn microsoft_auth(state: &AppState) -> CmdResult<MicrosoftAuth> {
    let client_id = crate::settings::microsoft_client_id().ok_or(accounts::missing_client_id())?;
    Ok(MicrosoftAuth::new(state.http().clone(), client_id))
}

/// Only one sign-in at a time: a new one ends the previous.
fn replace_login_task(state: &AppState, task: tauri::async_runtime::JoinHandle<()>) {
    let previous = state.login_task.lock().unwrap().replace(task);
    if let Some(previous) = previous {
        previous.abort();
    }
}

/// Save a finished sign-in and tell the UI.
fn finish_login(app: &AppHandle, state: &AppState, result: AuthResult<MinecraftSession>) -> CmdResult<Account> {
    let result = result
        .map_err(fail)
        .and_then(|session| accounts::store_microsoft_session(state, session).map_err(fail));
    let _ = match &result {
        Ok(_) => app.emit_all("auth-done", accounts::current(state)),
        Err(error) => app.emit_all("auth-error", error),
    };
    result
}

#[tauri::command]
pub fn cancel_microsoft_login(state: AppStateRef<'_>) {
    let task = state.login_task.lock().unwrap().take();
    if let Some(task) = task {
        task.abort();
    }
}

// ----------------------------------------------------------- settings

#[derive(Serialize)]
pub struct SettingsView {
    settings: Settings,
    /// Whether Microsoft sign-in is possible (settings, env or build-time id).
    microsoft_login_available: bool,
}

fn settings_view(settings: Settings) -> SettingsView {
    SettingsView {
        microsoft_login_available: crate::settings::microsoft_client_id().is_some(),
        settings,
    }
}

#[tauri::command]
pub fn get_settings(state: AppStateRef<'_>) -> SettingsView {
    settings_view(Settings::load(&state.root))
}

#[tauri::command]
pub fn save_settings(state: AppStateRef<'_>, mut settings: Settings) -> CmdResult<SettingsView> {
    // The language has its own command and applies at once; a form opened earlier must not undo it.
    settings.language = Settings::load(&state.root).language;
    settings.save(&state.root).map_err(fail)?;
    Ok(settings_view(settings))
}

/// Interface language ("es", "en"): also the language of the backend's messages from now on.
#[tauri::command]
pub fn set_language(state: AppStateRef<'_>, language: String) -> CmdResult<()> {
    types::i18n::set(Some(&language));
    let mut settings = Settings::load(&state.root);
    settings.language = Some(types::i18n::code(types::i18n::lang()).to_string());
    settings.save(&state.root).map_err(fail)
}

// ------------------------------------------------------------- launch

struct EventSink {
    app: AppHandle,
    id: Uuid,
}

impl LaunchSink for EventSink {
    fn status(&self, stage: &str, progress: Option<DownloadProgress>) {
        let payload = json!({ "instance_id": self.id, "stage": stage, "progress": progress });
        let _ = self.app.emit_all("launch-status", payload);
        if stage == "running" {
            let state = self.app.state::<Arc<AppState>>();
            crate::memory::game_started(&self.app, Settings::load(&state.root).minimize_on_launch);
        }
    }

    fn log(&self, line: String) {
        let seq = self.app.state::<Arc<AppState>>().logs.push(self.id, line.clone());
        // A suspended UI would only pile the lines up; it fetches the console when it comes back.
        if !crate::memory::in_background() {
            let _ = self.app.emit_all(
                "launch-log",
                json!({ "instance_id": self.id, "line": line, "seq": seq }),
            );
        }
    }

    fn private_update(&self, mut payload: serde_json::Value) {
        payload["instance_id"] = json!(self.id);
        let _ = self.app.emit_all("private-update", payload);
    }
}

/// Prepare and start an instance in the background. Progress, game output
/// and the final result are delivered as events.
#[tauri::command]
pub fn launch_instance(app: AppHandle, state: AppStateRef<'_>, id: Uuid) -> CmdResult<()> {
    let state = state.inner().clone();
    let (stop_tx, stop_rx) = oneshot::channel();
    {
        let mut running = state.running.lock().unwrap();
        if running.contains_key(&id) {
            return Err(types::t!(
                "Esta instancia ya está en ejecución.",
                "This instance is already running."
            )
            .into());
        }
        running.insert(id, Some(stop_tx));
    }
    state.logs.clear(id);

    tauri::async_runtime::spawn(async move {
        let sink = EventSink { app: app.clone(), id };
        let result = launch::run(&state, id, stop_rx, &sink).await;
        let none_running = {
            let mut running = state.running.lock().unwrap();
            running.remove(&id);
            running.is_empty()
        };

        let payload = match result {
            Ok(code) => {
                if let Some(code) = code.filter(|code| *code != 0) {
                    sink.log(types::t!(
                        "[Launcher] El juego terminó con código {code}.",
                        "[Launcher] The game exited with code {code}.",
                        code = code
                    ));
                }
                json!({ "instance_id": id, "code": code, "error": null })
            }
            Err(error) => {
                let message = fail(error);
                let error = (message != launch::CANCELLED).then_some(message);
                if let Some(error) = &error {
                    sink.log(format!("[Launcher] {error}"));
                }
                json!({ "instance_id": id, "code": null, "error": error })
            }
        };
        // The console already holds the exit lines when the UI fetches it on coming back.
        if none_running {
            crate::memory::games_finished(&app);
        }
        let _ = app.emit_all("launch-exit", payload);
    });
    Ok(())
}

#[tauri::command]
pub fn stop_instance(state: AppStateRef<'_>, id: Uuid) {
    let sender = state.running.lock().unwrap().get_mut(&id).and_then(Option::take);
    if let Some(sender) = sender {
        let _ = sender.send(());
    }
}

/// Verify every file of an instance (client, libraries, assets, Java) by hash
/// and download again what does not match. Progress is reported with the same
/// events as a launch; the instance cannot be started meanwhile.
#[tauri::command]
pub async fn repair_instance(app: AppHandle, state: AppStateRef<'_>, id: Uuid) -> CmdResult<()> {
    let state = state.inner().clone();
    {
        let mut running = state.running.lock().unwrap();
        if running.contains_key(&id) {
            return Err(types::t!(
                "Esta instancia está en uso. Ciérrala antes de repararla.",
                "This instance is in use. Close it before repairing it."
            )
            .into());
        }
        running.insert(id, None);
    }
    let sink = EventSink { app: app.clone(), id };
    sink.status("repair", None);
    let result = launch::repair(&state, id, &sink).await;
    state.running.lock().unwrap().remove(&id);
    // Clears the progress shown on the instance card.
    let _ = app.emit_all("launch-exit", json!({ "instance_id": id, "code": null, "error": null }));
    result.map_err(fail)
}

/// Download (first time) or update a private instance without starting the game. Uses the same
/// progress events as a launch.
#[tauri::command]
pub async fn sync_private_instance(app: AppHandle, state: AppStateRef<'_>, id: Uuid) -> CmdResult<Instance> {
    let state = state.inner().clone();
    {
        let mut running = state.running.lock().unwrap();
        if running.contains_key(&id) {
            return Err(types::t!(
                "Esta instancia está en uso. Ciérrala antes de actualizarla.",
                "This instance is in use. Close it before updating it."
            )
            .into());
        }
        running.insert(id, None);
    }
    let sink = EventSink { app: app.clone(), id };
    let result = crate::private_instances::sync(&state, id, &sink).await;
    state.running.lock().unwrap().remove(&id);
    let _ = app.emit_all("launch-exit", json!({ "instance_id": id, "code": null, "error": null }));
    result.map(|synced| synced.instance).map_err(fail)
}

/// "Reiniciar y actualizar": asks the running game of a private instance to close (the Takumi Gate mod
/// does it cleanly; otherwise the launcher closes it after a few seconds) and starts it again updated.
#[tauri::command]
pub fn restart_private_instance(state: AppStateRef<'_>, id: Uuid) -> CmdResult<()> {
    if !state.running.lock().unwrap().contains_key(&id) {
        return Err(types::t!("La instancia no está en ejecución.", "The instance is not running.").into());
    }
    let instance = state.instances.get(id).map_err(fail)?;
    if instance.managed.is_none() {
        return Err(types::t!(
            "Solo las instancias privadas se reinician para actualizar.",
            "Only private instances restart to update."
        )
        .into());
    }
    crate::private_runtime::request_restart(&state.instances.game_dir(id)).map_err(fail)
}

#[tauri::command]
pub fn running_instances(state: AppStateRef<'_>) -> Vec<Uuid> {
    state.running.lock().unwrap().keys().copied().collect()
}

/// What Ajustes shows about the PC: read when asked, nothing kept.
#[derive(Serialize)]
pub struct SystemView {
    profile: crate::system_info::SystemProfile,
    /// Most memory the game should get on this PC.
    ceiling_mb: u32,
    /// Automatic memory for a vanilla instance, as an example.
    vanilla_mb: u32,
}

#[tauri::command]
pub fn get_system_profile() -> SystemView {
    let profile = crate::system_info::read(true);
    let ceiling_mb = crate::tuning::ceiling_mb(profile.total_ram_mb);
    let vanilla = crate::tuning::GameProfile {
        loader: ModLoader::Vanilla,
        mod_count: 0,
    };
    let vanilla_mb = crate::tuning::need_mb(profile.total_ram_mb, &vanilla).min(ceiling_mb);
    SystemView {
        profile,
        ceiling_mb,
        vanilla_mb,
    }
}

/// Memory the launcher would give this instance automatically right now (for the instance settings).
#[tauri::command]
pub fn get_auto_memory(state: AppStateRef<'_>, id: Uuid) -> CmdResult<u32> {
    let instance = state.instances.get(id).map_err(fail)?;
    let profile = crate::system_info::read(false);
    let game = crate::tuning::GameProfile {
        loader: instance.mod_loader,
        mod_count: crate::tuning::count_mods(&state.instances.game_dir(id)),
    };
    let ceiling = crate::tuning::ceiling_mb(profile.total_ram_mb);
    Ok(crate::tuning::need_mb(profile.total_ram_mb, &game).min(ceiling))
}

/// Console of an instance in this session, for a UI that was suspended or reloaded.
#[tauri::command]
pub fn get_logs(state: AppStateRef<'_>, id: Uuid) -> crate::game_logs::LogSnapshot {
    state.logs.snapshot(id)
}
