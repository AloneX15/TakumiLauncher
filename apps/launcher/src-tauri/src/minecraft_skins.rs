//! The official skin and cape of the player's Microsoft account, seen by everyone in any online-mode server.
//!
//! This changes the real account, so nothing is done unless the player saves, the account is always the one the UI was
//! showing, and the skin it wore is kept in the gallery first (no copy, no change). Minecraft only lets players choose
//! among the capes they own; custom ones are Takumi's.

use crate::accounts::{self, Account, AccountKind};
use crate::commands::{fail, AppStateRef, CmdResult};
use crate::session::TIMEOUT;
use crate::skin_image::{model_param, Image, Kind, Texture, MAX_BYTES};
use crate::skin_library;
use crate::skins::SkinEdit;
use crate::state::AppState;
use anyhow::{anyhow, bail, Context};
use download_manager::reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

const API: &str = "https://api.minecraftservices.com/minecraft/profile";
const TEXTURES: &str = "https://textures.minecraft.net/texture";

#[derive(Debug, Clone, Deserialize)]
struct Profile {
    name: String,
    #[serde(default)]
    skins: Vec<ProfileSkin>,
    #[serde(default)]
    capes: Vec<ProfileCape>,
}

#[derive(Debug, Clone, Deserialize)]
struct ProfileSkin {
    state: String,
    url: String,
    #[serde(default)]
    variant: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ProfileCape {
    id: String,
    state: String,
    url: String,
    #[serde(default)]
    alias: String,
}

impl Profile {
    fn skin(&self) -> Option<&ProfileSkin> {
        self.skins.iter().find(|skin| skin.state == "ACTIVE")
    }

    fn cape(&self) -> Option<&ProfileCape> {
        self.capes.iter().find(|cape| cape.state == "ACTIVE")
    }
}

impl ProfileSkin {
    fn model(&self) -> &'static str {
        if self.variant.eq_ignore_ascii_case("slim") {
            "slim"
        } else {
            "classic"
        }
    }
}

/// What the Skins view shows of the Microsoft account.
#[derive(Debug, Serialize)]
pub struct MinecraftSkinView {
    account_id: String,
    username: String,
    model: String,
    skin: Option<Image>,
    capes: Vec<CapeView>,
}

#[derive(Debug, Serialize)]
struct CapeView {
    id: String,
    name: String,
    active: bool,
    /// Null when the image could not be downloaded; the cape can still be chosen.
    image: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum OfficialCapeEdit {
    Set { id: String },
    Remove,
}

/// Where a texture is downloaded from: only the hash of the address Minecraft gives is used.
fn texture_url(url: &str) -> Option<String> {
    let hash = url.rsplit('/').next()?;
    let valid = (32..=64).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit());
    valid.then(|| format!("{TEXTURES}/{hash}"))
}

async fn download(http: &Client, kind: Kind, url: &str) -> anyhow::Result<Texture> {
    let url = texture_url(url).context(types::t!(
        "Minecraft respondió con una imagen no válida.",
        "Minecraft answered with an invalid image."
    ))?;
    let response = http
        .get(url)
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(unreachable)?
        .error_for_status()
        .map_err(unreachable)?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_BYTES as u64)
    {
        bail!(types::t!(
            "Minecraft respondió con una imagen no válida.",
            "Minecraft answered with an invalid image."
        ));
    }
    Texture::read(kind, &response.bytes().await.map_err(unreachable)?)
}

fn unreachable(error: download_manager::reqwest::Error) -> anyhow::Error {
    tracing::debug!("minecraft services: {}", error.without_url());
    anyhow!(types::t!(
        "No se pudo conectar con Minecraft. Comprueba tu conexión e inténtalo de nuevo.",
        "Couldn't connect to Minecraft. Check your connection and try again."
    ))
}

async fn explain(response: Response) -> anyhow::Error {
    let status = response.status();
    if status == StatusCode::TOO_MANY_REQUESTS {
        return anyhow!(types::t!(
            "Minecraft limita los cambios seguidos. Espera un minuto e inténtalo de nuevo.",
            "Minecraft limits how often you can change this. Wait a minute and try again."
        ));
    }
    if status == StatusCode::UNAUTHORIZED {
        return anyhow!(types::t!(
            "La sesión de Microsoft ha caducado. Vuelve a iniciar sesión en Cuentas.",
            "The Microsoft session expired. Sign in again in Accounts."
        ));
    }
    let body: serde_json::Value = response.json().await.unwrap_or_default();
    let detail = body["errorMessage"]
        .as_str()
        .or(body["error"].as_str())
        .map_or_else(|| format!("HTTP {status}"), str::to_string);
    anyhow!(types::t!(
        "Minecraft no aceptó el cambio: {detail}",
        "Minecraft didn't accept the change: {detail}",
        detail = detail
    ))
}

/// Minecraft's profile API with one access token.
struct Services<'a> {
    http: &'a Client,
    api: &'a str,
    token: &'a str,
}

/// The token stopped working before its time (e.g. sessions closed from the Microsoft account).
#[derive(Debug)]
struct TokenRejected;

impl Services<'_> {
    async fn send(&self, request: RequestBuilder) -> anyhow::Result<Result<Response, TokenRejected>> {
        let response = request
            .bearer_auth(self.token)
            .header("accept", "application/json")
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(unreachable)?;
        match response.status() {
            StatusCode::UNAUTHORIZED => Ok(Err(TokenRejected)),
            status if status.is_success() => Ok(Ok(response)),
            _ => Err(explain(response).await),
        }
    }

    async fn profile(&self) -> anyhow::Result<Result<Profile, TokenRejected>> {
        match self.send(self.http.get(self.api)).await? {
            Ok(response) => Ok(Ok(response.json().await.map_err(unreachable)?)),
            Err(rejected) => Ok(Err(rejected)),
        }
    }

    /// Make a change. The answer is the new profile.
    async fn change(&self, request: RequestBuilder) -> anyhow::Result<Profile> {
        let expired = || {
            anyhow!(types::t!(
                "La sesión de Microsoft ha caducado. Vuelve a iniciar sesión en Cuentas.",
                "The Microsoft session expired. Sign in again in Accounts."
            ))
        };
        let response = self.send(request).await?.map_err(|_| expired())?;
        match response.json().await {
            Ok(profile) => Ok(profile),
            // The change is done; only its answer was not the expected one.
            Err(_) => self.profile().await?.map_err(|_| expired()),
        }
    }

    async fn set_skin(&self, texture: &Texture, model: &str) -> anyhow::Result<Profile> {
        let (content_type, body) = skin_form(&texture.png, model_param(model)?);
        self.change(
            self.http
                .post(format!("{}/skins", self.api))
                .header("content-type", content_type)
                .body(body),
        )
        .await
    }

    async fn remove_skin(&self) -> anyhow::Result<Profile> {
        self.change(self.http.delete(format!("{}/skins/active", self.api)))
            .await
    }

    async fn set_cape(&self, id: &str) -> anyhow::Result<Profile> {
        self.change(
            self.http
                .put(format!("{}/capes/active", self.api))
                .json(&serde_json::json!({ "capeId": id })),
        )
        .await
    }

    async fn remove_cape(&self) -> anyhow::Result<Profile> {
        self.change(self.http.delete(format!("{}/capes/active", self.api)))
            .await
    }
}

/// `multipart/form-data` with the arm model and the image: its content type and body.
fn skin_form(png: &[u8], model: &str) -> (String, Vec<u8>) {
    let boundary = format!("takumi-{}", uuid::Uuid::new_v4().simple());
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{model}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\n\
         Content-Type: image/png\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(png);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

fn account(state: &AppState, id: &str) -> anyhow::Result<Account> {
    accounts::current(state)
        .accounts
        .into_iter()
        .find(|account| account.id == id && account.kind == AccountKind::Microsoft)
        .context(types::t!(
            "Esa cuenta de Microsoft ya no está en el launcher.",
            "That Microsoft account is no longer in the launcher."
        ))
}

/// A working token for the account and its current profile. A rejected token is renewed once.
async fn open(state: &AppState, account: &Account) -> anyhow::Result<(String, Profile)> {
    for renewed in [false, true] {
        let token = accounts::microsoft_session(state, account).await?.access_token;
        let services = Services {
            http: state.http(),
            api: API,
            token: &token,
        };
        match services.profile().await? {
            Ok(profile) => return Ok((token, profile)),
            Err(TokenRejected) if !renewed => {
                state.sessions.lock().unwrap().remove(&account.id);
            }
            Err(TokenRejected) => {}
        }
    }
    bail!(types::t!(
        "La sesión de Microsoft ha caducado. Vuelve a iniciar sesión en Cuentas.",
        "The Microsoft session expired. Sign in again in Accounts."
    ))
}

async fn view(state: &AppState, account: &Account, profile: Profile) -> anyhow::Result<MinecraftSkinView> {
    let mut downloads = JoinSet::new();
    for (index, cape) in profile.capes.iter().enumerate() {
        let (http, url) = (state.http().clone(), cape.url.clone());
        downloads.spawn(async move { (index, download(&http, Kind::Cape, &url).await.ok()) });
    }
    let skin = match profile.skin() {
        Some(skin) => Some(download(state.http(), Kind::Skin, &skin.url).await?.image()),
        None => None,
    };
    let mut images = vec![None; profile.capes.len()];
    while let Some(done) = downloads.join_next().await {
        if let Ok((index, texture)) = done {
            images[index] = texture.map(|texture| texture.data_url());
        }
    }
    Ok(MinecraftSkinView {
        account_id: account.id.clone(),
        model: profile.skin().map_or("classic", ProfileSkin::model).to_string(),
        skin,
        capes: profile
            .capes
            .iter()
            .zip(images)
            .map(|(cape, image)| CapeView {
                id: cape.id.clone(),
                name: cape.alias.clone(),
                active: cape.state == "ACTIVE",
                image,
            })
            .collect(),
        username: profile.name,
    })
}

async fn save(
    state: &AppState,
    account_id: &str,
    skin: Option<SkinEdit>,
    cape: Option<OfficialCapeEdit>,
) -> anyhow::Result<MinecraftSkinView> {
    let account = account(state, account_id)?;
    // Checked before touching the account.
    let new_skin = skin.map(SkinEdit::check).transpose()?;
    let (token, mut profile) = open(state, &account).await?;
    if let Some(OfficialCapeEdit::Set { id }) = &cape {
        if !profile.capes.iter().any(|owned| &owned.id == id) {
            bail!(types::t!(
                "Esa capa no es de tu cuenta de Minecraft.",
                "That cape isn't in your Minecraft account."
            ));
        }
    }
    let services = Services {
        http: state.http(),
        api: API,
        token: &token,
    };

    if let Some(new_skin) = new_skin {
        let mut unchanged = false;
        if let Some(worn) = profile.skin() {
            let texture = download(state.http(), Kind::Skin, &worn.url).await?;
            skin_library::save(&state.root, &texture, worn.model(), None)?;
            unchanged = new_skin
                .as_ref()
                .is_some_and(|new| new.texture.id == texture.id && new.model == worn.model());
        }
        match &new_skin {
            Some(new) => {
                skin_library::save(&state.root, &new.texture, new.model, new.name.as_deref())?;
                if !unchanged {
                    profile = services.set_skin(&new.texture, new.model).await?;
                }
            }
            None => profile = services.remove_skin().await?,
        }
    }
    match cape {
        Some(OfficialCapeEdit::Set { id }) if profile.cape().map(|cape| &cape.id) != Some(&id) => {
            profile = services.set_cape(&id).await?;
        }
        Some(OfficialCapeEdit::Remove) if profile.cape().is_some() => profile = services.remove_cape().await?,
        _ => {}
    }
    view(state, &account, profile).await
}

#[tauri::command]
pub async fn get_minecraft_skin(state: AppStateRef<'_>, account_id: String) -> CmdResult<MinecraftSkinView> {
    let account = account(&state, &account_id).map_err(fail)?;
    let (_, profile) = open(&state, &account).await.map_err(fail)?;
    view(&state, &account, profile).await.map_err(fail)
}

#[tauri::command]
pub async fn save_minecraft_skin(
    state: AppStateRef<'_>,
    account_id: String,
    skin: Option<SkinEdit>,
    cape: Option<OfficialCapeEdit>,
) -> CmdResult<MinecraftSkinView> {
    save(&state, &account_id, skin, cape).await.map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin_image::tests::solid;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const PROFILE: &str = r#"{"id":"a","name":"Jugador",
        "skins":[{"id":"1","state":"ACTIVE","url":"http://textures.minecraft.net/texture/ab","variant":"SLIM"}],
        "capes":[{"id":"c1","state":"INACTIVE","url":"http://textures.minecraft.net/texture/cd","alias":"Migrator"},
                 {"id":"c2","state":"ACTIVE","url":"http://textures.minecraft.net/texture/ef","alias":"Vanilla"}]}"#;

    /// Answers each request in turn and returns what was received.
    async fn server(answers: Vec<(&'static str, &'static str)>) -> (String, tokio::task::JoinHandle<Vec<Vec<u8>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}/minecraft/profile", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let mut requests = Vec::new();
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut chunk = [0; 4096];
                loop {
                    let head = request.windows(4).position(|w| w == b"\r\n\r\n").map(|at| at + 4);
                    if let Some(head) = head {
                        let text = String::from_utf8_lossy(&request[..head]).to_lowercase();
                        let length = text
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: ")?.trim().parse().ok())
                            .unwrap_or(0);
                        if request.len() >= head + length {
                            break;
                        }
                    }
                    let read = stream.read(&mut chunk).await.unwrap();
                    assert!(read > 0, "request cut short");
                    request.extend_from_slice(&chunk[..read]);
                }
                let answer = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
                requests.push(request);
            }
            requests
        });
        (api, task)
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|window| window == needle)
    }

    #[test]
    fn reads_the_profile() {
        let profile: Profile = serde_json::from_str(PROFILE).unwrap();
        assert_eq!(profile.skin().unwrap().model(), "slim");
        assert_eq!(profile.cape().unwrap().id, "c2");
        let empty: Profile = serde_json::from_str(r#"{"name":"Jugador"}"#).unwrap();
        assert!(empty.skin().is_none() && empty.cape().is_none());
    }

    #[test]
    fn textures_come_only_from_minecraft() {
        let hash = "a".repeat(64);
        assert_eq!(
            texture_url(&format!("http://textures.minecraft.net/texture/{hash}")).unwrap(),
            format!("https://textures.minecraft.net/texture/{hash}")
        );
        assert_eq!(
            texture_url(&format!("http://evil.example/{hash}")).unwrap(),
            format!("https://textures.minecraft.net/texture/{hash}")
        );
        assert!(texture_url("http://textures.minecraft.net/texture/../x").is_none());
    }

    #[tokio::test]
    async fn uploads_the_skin_as_a_form() {
        let texture = Texture::read(Kind::Skin, &solid([1, 2, 3, 255])).unwrap();
        let (api, requests) = server(vec![("200 OK", PROFILE)]).await;
        let http = Client::new();
        let services = Services {
            http: &http,
            api: &api,
            token: "secret",
        };
        let profile = services.set_skin(&texture, "slim").await.unwrap();
        assert_eq!(profile.name, "Jugador");

        let request = &requests.await.unwrap()[0];
        assert!(request.starts_with(b"POST /minecraft/profile/skins HTTP/1.1\r\n"));
        assert!(contains(request, b"authorization: Bearer secret\r\n"));
        assert!(contains(request, b"name=\"variant\"\r\n\r\nslim\r\n--takumi-"));
        assert!(contains(request, &texture.png));
        assert!(request.ends_with(b"--\r\n"));
    }

    #[tokio::test]
    async fn chooses_and_removes_capes() {
        let (api, requests) = server(vec![("200 OK", PROFILE), ("200 OK", PROFILE), ("200 OK", PROFILE)]).await;
        let http = Client::new();
        let services = Services {
            http: &http,
            api: &api,
            token: "t",
        };
        services.set_cape("c1").await.unwrap();
        services.remove_cape().await.unwrap();
        services.remove_skin().await.unwrap();
        let requests = requests.await.unwrap();
        assert!(requests[0].starts_with(b"PUT /minecraft/profile/capes/active "));
        assert!(requests[0].ends_with(br#"{"capeId":"c1"}"#));
        assert!(requests[1].starts_with(b"DELETE /minecraft/profile/capes/active "));
        assert!(requests[2].starts_with(b"DELETE /minecraft/profile/skins/active "));
    }

    #[tokio::test]
    async fn a_change_with_an_empty_answer_reads_the_profile_again() {
        let (api, requests) = server(vec![("204 No Content", ""), ("200 OK", PROFILE)]).await;
        let http = Client::new();
        let services = Services {
            http: &http,
            api: &api,
            token: "t",
        };
        assert_eq!(services.remove_skin().await.unwrap().name, "Jugador");
        assert!(requests.await.unwrap()[1].starts_with(b"GET /minecraft/profile "));
    }

    #[tokio::test]
    async fn explains_refusals() {
        let refusal = r#"{"errorMessage":"Could not validate image data."}"#;
        let (api, _requests) = server(vec![
            ("400 Bad Request", refusal),
            ("429 Too Many Requests", ""),
            ("401 Unauthorized", ""),
        ])
        .await;
        let http = Client::new();
        let services = Services {
            http: &http,
            api: &api,
            token: "t",
        };
        let error = services.remove_skin().await.unwrap_err().to_string();
        assert!(error.contains("Could not validate image data."), "{error}");
        assert!(services.remove_skin().await.is_err());
        assert!(matches!(services.profile().await, Ok(Err(TokenRejected))));
    }
}
