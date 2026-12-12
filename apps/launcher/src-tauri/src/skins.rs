//! Skins view: the Takumi account's skin and cape, stored on the website (`/api/launcher/skin`) and shown in game by
//! the Takumi Skins mod. The official ones are in [`crate::minecraft_skins`].

use crate::commands::{fail, AppStateRef, CmdResult};
use crate::session;
use crate::skin_image::{model_param, Image, Kind, Texture, MAX_BYTES};
use crate::skin_library;
use crate::state::{write_atomic, AppState};
use anyhow::Context;
use download_manager::reqwest::{RequestBuilder, StatusCode};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
struct SkinInfo {
    skin: Option<String>,
    model: String,
    cape: Option<String>,
}

/// What the Skins view shows of the Takumi account.
#[derive(Debug, Serialize)]
pub struct SkinView {
    model: String,
    skin: Option<Image>,
    cape: Option<Image>,
}

/// A change of skin, as the UI sends it: the image it was previewing, or none.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum SkinEdit {
    Set {
        image: String,
        model: String,
        #[serde(default)]
        name: Option<String>,
    },
    Remove,
}

/// A checked [`SkinEdit::Set`].
pub struct NewSkin {
    pub texture: Texture,
    pub model: &'static str,
    pub name: Option<String>,
}

impl SkinEdit {
    /// `None` removes the skin.
    pub fn check(self) -> anyhow::Result<Option<NewSkin>> {
        Ok(match self {
            SkinEdit::Set { image, model, name } => Some(NewSkin {
                texture: Texture::from_data_url(Kind::Skin, &image)?,
                model: model_param(&model)?,
                name,
            }),
            SkinEdit::Remove => None,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CapeEdit {
    Set { image: String },
    Remove,
}

/// An image the player picked, to preview before saving anything.
#[derive(Debug, Serialize)]
pub struct PickedImage {
    id: String,
    image: String,
    /// Arms the skin seems to be drawn for.
    model: &'static str,
    name: Option<String>,
}

async fn request(token: &str, request: RequestBuilder) -> anyhow::Result<SkinInfo> {
    let response = request
        .bearer_auth(token)
        .timeout(session::TIMEOUT)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!(session::unreachable()))?;
    if !response.status().is_success() {
        return Err(session::api_error(response).await);
    }
    Ok(response.json().await?)
}

fn endpoint() -> String {
    session::endpoint("/api/launcher/skin")
}

async fn texture(state: &AppState, token: &str, kind: Kind, sha: Option<&str>) -> anyhow::Result<Option<Texture>> {
    let Some(sha) = sha.filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())) else {
        return Ok(None);
    };
    let response = state
        .http()
        .get(session::endpoint(&format!("/api/skins/textures/{sha}.png")))
        .bearer_auth(token)
        .timeout(session::TIMEOUT)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!(session::unreachable()))?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(session::api_error(response).await);
    }
    Texture::read(kind, &response.bytes().await?).map(Some)
}

async fn view(state: &AppState, token: &str, info: SkinInfo) -> anyhow::Result<SkinView> {
    let (skin, cape) = tokio::try_join!(
        texture(state, token, Kind::Skin, info.skin.as_deref()),
        texture(state, token, Kind::Cape, info.cape.as_deref()),
    )?;
    Ok(SkinView {
        model: info.model,
        skin: skin.as_ref().map(Texture::image),
        cape: cape.as_ref().map(Texture::image),
    })
}

async fn fetch(state: &AppState) -> anyhow::Result<SkinView> {
    let token = session::api_token(state)?;
    let info = request(&token, state.http().get(endpoint())).await?;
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

async fn save(state: &AppState, skin: Option<SkinEdit>, cape: Option<CapeEdit>) -> anyhow::Result<SkinView> {
    // Everything is checked before changing anything.
    let new_skin = skin.map(SkinEdit::check).transpose()?;
    let new_cape = match cape {
        Some(CapeEdit::Set { image }) => Some(Some(Texture::from_data_url(Kind::Cape, &image)?)),
        Some(CapeEdit::Remove) => Some(None),
        None => None,
    };
    let token = session::api_token(state)?;
    let http = state.http();
    let mut info = request(&token, http.get(endpoint())).await?;

    if let Some(new_skin) = new_skin {
        let worn = texture(state, &token, Kind::Skin, info.skin.as_deref()).await?;
        if let Some(worn) = &worn {
            skin_library::save(&state.root, worn, model_param(&info.model).unwrap_or("classic"), None)?;
        }
        let change = match &new_skin {
            Some(new) => {
                skin_library::save(&state.root, &new.texture, new.model, new.name.as_deref())?;
                if worn.is_some_and(|worn| worn.id == new.texture.id) {
                    // Only the arms: nothing to upload.
                    http.patch(endpoint()).json(&serde_json::json!({ "model": new.model }))
                } else {
                    http.put(endpoint())
                        .query(&[("kind", "skin"), ("model", new.model)])
                        .header("content-type", "image/png")
                        .body(new.texture.png.clone())
                }
            }
            None => http.delete(endpoint()).query(&[("kind", "skin")]),
        };
        info = request(&token, change).await?;
        notify_running_games(state);
    }
    if let Some(new_cape) = new_cape {
        let change = match new_cape {
            Some(cape) => http
                .put(endpoint())
                .query(&[("kind", "cape")])
                .header("content-type", "image/png")
                .body(cape.png),
            None => http.delete(endpoint()).query(&[("kind", "cape")]),
        };
        info = request(&token, change).await?;
        notify_running_games(state);
    }
    view(state, &token, info).await
}

fn read_file(path: &Path, kind: &str) -> anyhow::Result<PickedImage> {
    let kind = match kind {
        "cape" => Kind::Cape,
        _ => Kind::Skin,
    };
    let cant_read = || types::t!("No se puede leer {path}", "Can't read {path}", path = path.display());
    let size = std::fs::metadata(path).with_context(cant_read)?.len();
    // Not even opened when it is too large to be a skin.
    let bytes = if size > MAX_BYTES as u64 {
        vec![0; MAX_BYTES + 1]
    } else {
        std::fs::read(path).with_context(cant_read)?
    };
    let texture = Texture::read(kind, &bytes)?;
    Ok(PickedImage {
        model: texture.model(),
        image: texture.data_url(),
        name: path.file_stem().map(|name| name.to_string_lossy().into_owned()),
        id: texture.id,
    })
}

#[tauri::command]
pub async fn get_skin(state: AppStateRef<'_>) -> CmdResult<SkinView> {
    fetch(&state).await.map_err(fail)
}

#[tauri::command]
pub async fn save_skin(state: AppStateRef<'_>, skin: Option<SkinEdit>, cape: Option<CapeEdit>) -> CmdResult<SkinView> {
    save(&state, skin, cape).await.map_err(fail)
}

/// Check an image the player picked or dropped. Nothing is saved or sent.
#[tauri::command]
pub async fn read_skin_file(path: String, kind: String) -> CmdResult<PickedImage> {
    read_file(Path::new(&path), &kind).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin_image::tests::solid;

    #[test]
    fn edits_are_checked_before_anything_is_sent() {
        let image = Texture::read(Kind::Skin, &solid([1, 2, 3, 255])).unwrap().data_url();
        let edit = |json: serde_json::Value| serde_json::from_value::<SkinEdit>(json).unwrap().check();
        let set = edit(serde_json::json!({ "action": "set", "image": image, "model": "slim", "name": "Mía" }));
        let set = set.unwrap().unwrap();
        assert_eq!((set.model, set.name.as_deref()), ("slim", Some("Mía")));
        assert!(edit(serde_json::json!({ "action": "remove" })).unwrap().is_none());
        assert!(edit(serde_json::json!({ "action": "set", "image": image, "model": "x" })).is_err());
        assert!(edit(serde_json::json!({ "action": "set", "image": "data:text/html,x", "model": "slim" })).is_err());
    }

    #[test]
    fn reads_the_picked_file() {
        let dir = std::env::temp_dir().join(format!("takumi-pick-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mi skin.png");
        std::fs::write(&file, solid([1, 2, 3, 255])).unwrap();
        let picked = read_file(&file, "skin").unwrap();
        assert_eq!(picked.name.as_deref(), Some("mi skin"));
        assert!(read_file(&file, "cape").is_err());
        std::fs::write(&file, vec![0; MAX_BYTES * 2]).unwrap();
        assert!(read_file(&file, "skin").is_err());
        assert!(read_file(&dir.join("missing.png"), "skin").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
