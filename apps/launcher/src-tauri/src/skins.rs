//! Skins view: the Takumi account's skin and cape, stored on the website (`/api/launcher/skin`) and shown in game by
//! the Takumi Skins mod. Images reach the UI as `data:` URLs, so the page's CSP needs no new host.

use crate::commands::{fail, AppStateRef, CmdResult};
use crate::session;
use crate::state::{write_atomic, AppState};
use anyhow::{bail, Context};
use base64::Engine;
use download_manager::reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The website rejects larger images; checked here too so a wrong file fails fast.
const MAX_TEXTURE_BYTES: u64 = 256 * 1024;

#[derive(Debug, Deserialize)]
struct SkinInfo {
    skin: Option<String>,
    model: String,
    cape: Option<String>,
}

/// What the Skins view shows.
#[derive(Debug, Serialize)]
pub struct SkinView {
    pub model: String,
    /// `data:image/png;base64,…` or null.
    pub skin: Option<String>,
    pub cape: Option<String>,
}

fn kind_param(kind: &str) -> anyhow::Result<&'static str> {
    match kind {
        "skin" => Ok("skin"),
        "cape" => Ok("cape"),
        _ => bail!(types::t!("Tipo de imagen no válido.", "Invalid image type.")),
    }
}

fn model_param(model: &str) -> anyhow::Result<&'static str> {
    match model {
        "classic" => Ok("classic"),
        "slim" => Ok("slim"),
        _ => bail!(types::t!("Modelo de brazos no válido.", "Invalid arm model.")),
    }
}

async fn check(response: download_manager::reqwest::Response) -> anyhow::Result<download_manager::reqwest::Response> {
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(session::api_error(response).await)
    }
}

async fn texture(state: &AppState, token: &str, sha: Option<&str>) -> anyhow::Result<Option<String>> {
    let Some(sha) = sha.filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())) else {
        return Ok(None);
    };
    let response = state
        .http()
        .get(session::endpoint(&format!("/api/skins/textures/{sha}.png")))
        .bearer_auth(token)
        .timeout(session::TIMEOUT)
        .send()
        .await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let bytes = check(response).await?.bytes().await?;
    Ok(Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    )))
}

async fn view(state: &AppState, token: &str, info: SkinInfo) -> anyhow::Result<SkinView> {
    Ok(SkinView {
        skin: texture(state, token, info.skin.as_deref()).await?,
        cape: texture(state, token, info.cape.as_deref()).await?,
        model: info.model,
    })
}

async fn fetch(state: &AppState) -> anyhow::Result<SkinView> {
    let token = session::api_token(state)?;
    let response = state
        .http()
        .get(session::endpoint("/api/launcher/skin"))
        .bearer_auth(&token)
        .timeout(session::TIMEOUT)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!(session::unreachable()))?;
    let info = check(response).await?.json::<SkinInfo>().await?;
    view(state, &token, info).await
}

/// Tells running games to ask for skins again (the Takumi Skins mod watches `.takumi/skin.json`).
fn notify_running_games(state: &AppState) {
    let running: Vec<_> = state.running.lock().unwrap().keys().copied().collect();
    for id in running {
        let file: PathBuf = state.instances.game_dir(id).join(".takumi").join("skin.json");
        let body = format!("{{\"at\":\"{}\"}}\n", chrono::Utc::now().to_rfc3339());
        let written = file
            .parent()
            .map(std::fs::create_dir_all)
            .transpose()
            .map_err(anyhow::Error::from)
            .and_then(|_| write_atomic(&file, body.as_bytes()).map_err(anyhow::Error::from));
        if let Err(error) = written {
            tracing::debug!("no se pudo avisar al juego del cambio de skin: {error:#}");
        }
    }
}

async fn after_change(state: &AppState, response: download_manager::reqwest::Response) -> anyhow::Result<SkinView> {
    let info = check(response).await?.json::<SkinInfo>().await?;
    notify_running_games(state);
    let token = session::api_token(state)?;
    view(state, &token, info).await
}

async fn upload(state: &AppState, path: &str, kind: &str, model: &str) -> anyhow::Result<SkinView> {
    let kind = kind_param(kind)?;
    let model = model_param(model)?;
    let path = PathBuf::from(path);
    let size = std::fs::metadata(&path)
        .with_context(|| types::t!("No se puede leer {path}", "Can't read {path}", path = path.display()))?
        .len();
    if size > MAX_TEXTURE_BYTES {
        bail!(types::t!(
            "La imagen pesa demasiado (máximo 256 KB).",
            "The image is too large (256 KB maximum)."
        ));
    }
    let bytes = std::fs::read(&path)
        .with_context(|| types::t!("No se puede leer {path}", "Can't read {path}", path = path.display()))?;
    let token = session::api_token(state)?;
    let response = state
        .http()
        .put(session::endpoint(&format!(
            "/api/launcher/skin?kind={kind}&model={model}"
        )))
        .bearer_auth(&token)
        .header("content-type", "image/png")
        .body(bytes)
        .timeout(session::TIMEOUT)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!(session::unreachable()))?;
    after_change(state, response).await
}

async fn set_model(state: &AppState, model: &str) -> anyhow::Result<SkinView> {
    let model = model_param(model)?;
    let token = session::api_token(state)?;
    let response = state
        .http()
        .patch(session::endpoint("/api/launcher/skin"))
        .bearer_auth(&token)
        .json(&serde_json::json!({ "model": model }))
        .timeout(session::TIMEOUT)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!(session::unreachable()))?;
    after_change(state, response).await
}

async fn delete(state: &AppState, kind: &str) -> anyhow::Result<SkinView> {
    let kind = kind_param(kind)?;
    let token = session::api_token(state)?;
    let response = state
        .http()
        .delete(session::endpoint(&format!("/api/launcher/skin?kind={kind}")))
        .bearer_auth(&token)
        .timeout(session::TIMEOUT)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!(session::unreachable()))?;
    after_change(state, response).await
}

#[tauri::command]
pub async fn get_skin(state: AppStateRef<'_>) -> CmdResult<SkinView> {
    fetch(&state).await.map_err(fail)
}

#[tauri::command]
pub async fn upload_skin(state: AppStateRef<'_>, path: String, kind: String, model: String) -> CmdResult<SkinView> {
    upload(&state, &path, &kind, &model).await.map_err(fail)
}

#[tauri::command]
pub async fn set_skin_model(state: AppStateRef<'_>, model: String) -> CmdResult<SkinView> {
    set_model(&state, &model).await.map_err(fail)
}

#[tauri::command]
pub async fn delete_skin(state: AppStateRef<'_>, kind: String) -> CmdResult<SkinView> {
    delete(&state, &kind).await.map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_kinds_and_models_reach_the_url() {
        assert_eq!(kind_param("skin").unwrap(), "skin");
        assert_eq!(kind_param("cape").unwrap(), "cape");
        assert!(kind_param("skin&model=x").is_err());
        assert_eq!(model_param("slim").unwrap(), "slim");
        assert!(model_param("wide").is_err());
    }
}
