//! TakumiLauncher - Update Engine
//!
//! Self-update of the launcher: which installers belong to a release ([`verify_and_parse`]) and how this copy
//! is replaced with one of them ([`Installation`]). Downloading and the interface live in the app
//! (`apps/launcher/src-tauri/src/updates.rs`); the whole design is in docs/UPDATES.md.
//!
//! Every release carries `takumi-update.json`, written by scripts/sign-update.mjs: the version and the SHA-256 of
//! each installer, signed with Ed25519. Nothing is installed unless that signature matches a key compiled into the
//! launcher, so neither the website nor the file host can push a different program, or an old one, to players.

mod install;

pub use install::Installation;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::Deserialize;
use thiserror::Error;

/// Public keys of the release signing key, one per line (several while a key is being replaced).
const PUBLIC_KEYS: &str = match option_env!("TAKUMI_UPDATE_PUBKEY") {
    // Only to test the whole update with a throwaway key.
    Some(keys) if !keys.is_empty() => keys,
    _ => include_str!("../update-key.pub"),
};

/// Only format understood by this launcher.
const FORMAT: u32 = 1;
const PRODUCT: &str = "takumi-launcher";

#[derive(Error, Debug)]
pub enum UpdateError {
    #[error("{}", types::t!("La firma de la actualización no es válida: no se instalará.", "The update's signature is invalid: it won't be installed."))]
    BadSignature,

    #[error("{}", types::t!("Información de actualización no válida: {e}", "Invalid update information: {e}", e = .0))]
    Invalid(String),

    #[error("{}", types::t!("No se pudo instalar la actualización: {e}", "The update could not be installed: {e}", e = .0))]
    Install(String),

    #[error("{}", types::t!("No se pudo instalar la actualización: {e}", "The update could not be installed: {e}", e = .0))]
    Io(#[from] std::io::Error),
}

pub type UpdateResult<T> = Result<T, UpdateError>;

/// A published launcher version whose signature has been checked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Release {
    format: u32,
    product: String,
    pub version: String,
    pub files: Vec<ReleaseFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseFile {
    /// `windows`, `macos` or `linux`.
    pub platform: String,
    /// `setup`, `dmg` or `appimage`: the same names the website uses.
    pub kind: String,
    pub sha256: String,
    pub size: u64,
}

impl Release {
    /// The installer that replaces `installation`, if this release has one.
    pub fn file_for(&self, installation: &Installation) -> Option<&ReleaseFile> {
        self.files
            .iter()
            .find(|file| file.platform == installation.platform() && file.kind == installation.kind())
    }
}

/// `takumi-update.json`: the signature covers the exact bytes of `release`.
#[derive(Deserialize)]
struct Envelope {
    release: String,
    signature: String,
}

/// Checks `takumi-update.json` against the keys of this launcher and returns its content.
pub fn verify_and_parse(text: &str) -> UpdateResult<Release> {
    verify_with(text, PUBLIC_KEYS)
}

fn verify_with(text: &str, public_keys: &str) -> UpdateResult<Release> {
    let invalid = |error: serde_json::Error| UpdateError::Invalid(error.to_string());
    let envelope: Envelope = serde_json::from_str(text).map_err(invalid)?;
    let signature = BASE64
        .decode(envelope.signature.trim())
        .map_err(|_| UpdateError::BadSignature)?;
    let trusted = public_keys
        .split_whitespace()
        .filter_map(|key| BASE64.decode(key).ok())
        .any(|key| {
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &key)
                .verify(envelope.release.as_bytes(), &signature)
                .is_ok()
        });
    if !trusted {
        return Err(UpdateError::BadSignature);
    }
    let release: Release = serde_json::from_str(&envelope.release).map_err(invalid)?;
    validate(&release)?;
    Ok(release)
}

fn validate(release: &Release) -> UpdateResult<()> {
    let invalid = |message: String| Err(UpdateError::Invalid(message));
    if release.format != FORMAT || release.product != PRODUCT {
        return invalid(format!("{} (formato {})", release.product, release.format));
    }
    if !is_version(&release.version) {
        return invalid(format!("versión «{}»", release.version));
    }
    for file in &release.files {
        if file.sha256.len() != 64 || !file.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return invalid(format!("hash de {}", file.kind));
        }
    }
    Ok(())
}

/// `1.2.3` or `1.2.3-beta.1`. Versions end up in URLs and file names, so nothing else is accepted.
pub fn is_version(version: &str) -> bool {
    let (core, pre) = version.split_once('-').unwrap_or((version, "0"));
    let numbers: Vec<&str> = core.split('.').collect();
    version.len() <= 64
        && numbers.len() == 3
        && numbers
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && pre
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn keypair() -> (Ed25519KeyPair, String) {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let public = BASE64.encode(pair.public_key().as_ref());
        (pair, public)
    }

    fn signed(release: &str, pair: &Ed25519KeyPair) -> String {
        let signature = BASE64.encode(pair.sign(release.as_bytes()).as_ref());
        serde_json::json!({ "release": release, "signature": signature }).to_string()
    }

    fn release(version: &str) -> String {
        format!(
            r#"{{"format":1,"product":"takumi-launcher","version":"{version}","files":[{{"platform":"windows","kind":"setup","sha256":"{HASH}","size":3}}]}}"#
        )
    }

    /// Output of scripts/sign-update.mjs with a throwaway key: both sides must keep agreeing.
    #[test]
    fn accepts_what_the_release_script_writes() {
        let text = include_str!("../tests/takumi-update.json");
        let release = verify_with(text, "8OoSSctSnEbt2qd7Dmf9VYQpJz2Cl7jB9KVZk+FuaPQ=").unwrap();
        assert_eq!(release.version, "1.2.3");
        let kinds: Vec<_> = release.files.iter().map(|f| (&*f.platform, &*f.kind)).collect();
        assert_eq!(kinds, [("windows", "setup"), ("macos", "dmg"), ("linux", "appimage")]);
        assert_eq!(release.files[0].sha256, HASH);
        // Not signed with the real key.
        assert!(matches!(verify_and_parse(text), Err(UpdateError::BadSignature)));
    }

    #[test]
    fn the_built_in_keys_are_valid() {
        assert!(PUBLIC_KEYS.split_whitespace().count() >= 1);
        for key in PUBLIC_KEYS.split_whitespace() {
            assert_eq!(BASE64.decode(key).unwrap().len(), 32);
        }
    }

    #[test]
    fn rejects_tampering_and_other_keys() {
        let (pair, public) = keypair();
        let (_, other) = keypair();
        let text = signed(&release("0.2.0"), &pair);
        assert_eq!(verify_with(&text, &public).unwrap().version, "0.2.0");
        // While a key is being replaced, either one is accepted.
        assert!(verify_with(&text, &format!("{other}\n{public}\n")).is_ok());
        // An old release announced as a newer one.
        for (text, keys) in [
            (text.replace("0.2.0", "9.9.9"), &public),
            (text.clone(), &other),
            (text.clone(), &String::new()),
        ] {
            assert!(matches!(verify_with(&text, keys), Err(UpdateError::BadSignature)));
        }
        assert!(matches!(verify_with("<html>", &public), Err(UpdateError::Invalid(_))));
    }

    #[test]
    fn rejects_unexpected_content_even_when_signed() {
        let (pair, public) = keypair();
        let good = release("0.2.0");
        for text in [
            good.replace(r#""format":1"#, r#""format":2"#),
            good.replace("takumi-launcher", "other-app"),
            good.replace("0.2.0", "../0.2.0"),
            good.replace(HASH, "abc"),
        ] {
            assert!(
                matches!(
                    verify_with(&signed(&text, &pair), &public),
                    Err(UpdateError::Invalid(_))
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn versions() {
        for ok in ["0.1.0", "10.20.30", "1.0.0-beta.1", "1.0.0-rc-2"] {
            assert!(is_version(ok), "{ok}");
        }
        for bad in [
            "",
            "1.0",
            "1.0.0.0",
            "v1.0.0",
            "1.0.0-",
            "1.0.0/..",
            "1.0.0-a/b",
            "1..0",
            "1.0.0-a..b",
        ] {
            assert!(!is_version(bad), "{bad}");
        }
    }
}
