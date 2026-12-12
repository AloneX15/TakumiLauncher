//! The player's skins on this computer (`<root>/skins/`): every skin worn from the launcher, and the one it replaced,
//! so going back is one click away.
//!
//! One `<id>.png` per skin with a `<id>.json` next to it. Each skin stands alone: a damaged or missing `.json` only
//! loses that skin's name.

use crate::commands::{fail, AppStateRef, CmdResult};
use crate::skin_image::{model_param, Kind, Texture};
use crate::state::write_atomic;
use anyhow::{bail, Context};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Far more than anyone browses. When full, saving asks to remove some instead of forgetting the oldest silently.
const MAX_SKINS: usize = 200;
const MAX_NAME: usize = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Details {
    model: String,
    #[serde(default)]
    name: Option<String>,
    used_at: DateTime<Utc>,
}

/// A saved skin, as the UI shows it.
#[derive(Debug, Clone, Serialize)]
pub struct SavedSkin {
    pub id: String,
    pub image: String,
    pub model: String,
    pub name: Option<String>,
    pub used_at: DateTime<Utc>,
}

fn dir(root: &Path) -> PathBuf {
    root.join("skins")
}

fn is_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn ids(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir(root)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.strip_suffix(".png").map(str::to_string))
        .filter(|id| is_id(id))
        .collect()
}

fn details(root: &Path, id: &str) -> Option<Details> {
    let text = std::fs::read_to_string(dir(root).join(format!("{id}.json"))).ok()?;
    let details: Details = serde_json::from_str(&text).ok()?;
    model_param(&details.model).is_ok().then_some(details)
}

/// Saved skins, the last used first.
pub fn list(root: &Path) -> Vec<SavedSkin> {
    let mut skins: Vec<SavedSkin> = ids(root)
        .into_iter()
        .filter_map(|id| {
            let path = dir(root).join(format!("{id}.png"));
            let texture = Texture::read(Kind::Skin, &std::fs::read(&path).ok()?).ok()?;
            let details = details(root, &id).unwrap_or_else(|| Details {
                model: texture.model().to_string(),
                name: None,
                used_at: std::fs::metadata(&path)
                    .and_then(|meta| meta.modified())
                    .map_or_else(|_| Utc::now(), DateTime::from),
            });
            Some(SavedSkin {
                image: texture.data_url(),
                id,
                model: details.model,
                name: details.name,
                used_at: details.used_at,
            })
        })
        .collect();
    skins.sort_by_key(|skin| std::cmp::Reverse(skin.used_at));
    skins
}

/// Save a skin, or bring it to the front if it was there. Without a `name` it keeps the one it had.
pub fn save(root: &Path, texture: &Texture, model: &str, name: Option<&str>) -> anyhow::Result<()> {
    let model = model_param(model)?.to_string();
    let saved = ids(root);
    if !saved.contains(&texture.id) && saved.len() >= MAX_SKINS {
        bail!(types::t!(
            "Tu galería está llena ({max} skins). Quita alguna que ya no uses y vuelve a guardar.",
            "Your gallery is full ({max} skins). Remove some you no longer use and save again.",
            max = MAX_SKINS
        ));
    }
    let name = name
        .map(|name| name.trim().chars().take(MAX_NAME).collect::<String>())
        .filter(|name| !name.is_empty())
        .or_else(|| details(root, &texture.id).and_then(|details| details.name));
    let details = Details {
        model,
        name,
        used_at: Utc::now(),
    };
    let file = |extension: &str| dir(root).join(format!("{}.{extension}", texture.id));
    write_atomic(&file("png"), &texture.png)
        .and_then(|()| write_atomic(&file("json"), &serde_json::to_vec(&details)?))
        .context(types::t!(
            "No se pudo guardar la skin en tu galería.",
            "Couldn't save the skin to your gallery."
        ))
}

pub fn remove(root: &Path, id: &str) -> anyhow::Result<()> {
    if !is_id(id) {
        bail!(types::t!("Skin no encontrada.", "Skin not found."));
    }
    for extension in ["png", "json"] {
        match std::fs::remove_file(dir(root).join(format!("{id}.{extension}"))) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn list_saved_skins(state: AppStateRef<'_>) -> CmdResult<Vec<SavedSkin>> {
    Ok(list(&state.root))
}

#[tauri::command]
pub async fn remove_saved_skin(state: AppStateRef<'_>, id: String) -> CmdResult<Vec<SavedSkin>> {
    remove(&state.root, &id).map_err(fail)?;
    Ok(list(&state.root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin_image::tests::solid;

    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("takumi-skins-{name}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn skin(red: u8) -> Texture {
        Texture::read(Kind::Skin, &solid([red, 10, 10, 255])).unwrap()
    }

    #[test]
    fn keeps_each_skin_once_with_the_last_used_first() {
        let root = root("order");
        assert!(list(&root).is_empty());
        save(&root, &skin(1), "classic", Some("Uno")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        save(&root, &skin(2), "slim", None).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        // Worn again with other arms: moves to the front and keeps its name.
        save(&root, &skin(1), "slim", None).unwrap();

        let skins = list(&root);
        assert_eq!(skins.len(), 2);
        assert_eq!(skins[0].id, skin(1).id);
        assert_eq!(
            (skins[0].model.as_str(), skins[0].name.as_deref()),
            ("slim", Some("Uno"))
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_damaged_file_never_hides_the_rest() {
        let root = root("damaged");
        save(&root, &skin(1), "slim", Some("Uno")).unwrap();
        save(&root, &skin(2), "classic", None).unwrap();
        std::fs::write(dir(&root).join(format!("{}.json", skin(1).id)), "{").unwrap();
        std::fs::write(dir(&root).join(format!("{}.png", "a".repeat(64))), "not a png").unwrap();
        std::fs::write(dir(&root).join("notes.png"), "x").unwrap();

        let skins = list(&root);
        assert_eq!(skins.len(), 2);
        let damaged = skins.iter().find(|s| s.id == skin(1).id).unwrap();
        assert_eq!((damaged.model.as_str(), damaged.name.as_deref()), ("classic", None));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn removes_only_skins_of_the_gallery() {
        let root = root("remove");
        save(&root, &skin(1), "classic", None).unwrap();
        std::fs::write(root.join("accounts.json"), "{}").unwrap();
        assert!(remove(&root, "../accounts").is_err());
        assert!(root.join("accounts.json").exists());
        remove(&root, &skin(1).id).unwrap();
        assert!(list(&root).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_full_gallery_says_so_instead_of_forgetting() {
        let root = root("full");
        std::fs::create_dir_all(dir(&root)).unwrap();
        for i in 0..MAX_SKINS {
            std::fs::write(dir(&root).join(format!("{i:064x}.png")), "").unwrap();
        }
        assert!(save(&root, &skin(1), "classic", None).is_err());
        assert_eq!(ids(&root).len(), MAX_SKINS);
        std::fs::remove_dir_all(root).unwrap();
    }
}
