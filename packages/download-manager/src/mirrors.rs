//! Official mirrors for servers some networks cannot reach.
//!
//! `maven.fabricmc.net` and `meta.fabricmc.net` sit behind Cloudflare addresses that a few providers block (the
//! connection just never answers), which stops Fabric from installing. Fabric publishes the same content on
//! `maven2.fabricmc.net` and `meta2.fabricmc.net`, hosted on its own server, and these are tried when the usual one
//! cannot be reached. A server that failed to connect is remembered for a while, so the next files go straight to the
//! mirror instead of each one waiting for the connection to time out.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// (usual host, mirror host). Same paths and files on both.
const MIRRORS: &[(&str, &str)] = &[
    ("maven.fabricmc.net", "maven2.fabricmc.net"),
    ("meta.fabricmc.net", "meta2.fabricmc.net"),
];

/// How long a host that could not be reached is tried last.
const REMEMBER: Duration = Duration::from_secs(10 * 60);

static UNREACHABLE: Mutex<Vec<(&'static str, Instant)>> = Mutex::new(Vec::new());

fn host_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', ':', '?', '#']).unwrap_or(rest.len());
    Some(&rest[..end])
}

fn usual_host(url: &str) -> Option<&'static str> {
    let host = host_of(url)?;
    MIRRORS
        .iter()
        .map(|(usual, _)| *usual)
        .find(|usual| host.eq_ignore_ascii_case(usual))
}

fn is_remembered(host: &'static str, now: Instant) -> bool {
    let mut list = UNREACHABLE.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|(_, since)| now.duration_since(*since) < REMEMBER);
    list.iter().any(|(h, _)| *h == host)
}

/// The URLs to try, in order: the given one and, when it has a mirror, the mirror (first when the usual host has just
/// failed). Always at least the given URL.
pub fn candidates(url: &str) -> Vec<String> {
    let Some(usual) = usual_host(url) else {
        return vec![url.to_string()];
    };
    let mirror = MIRRORS
        .iter()
        .find(|(u, _)| *u == usual)
        .map(|(_, m)| *m)
        .unwrap_or(usual);
    let mirrored = url.replacen(usual, mirror, 1);
    if is_remembered(usual, Instant::now()) {
        vec![mirrored, url.to_string()]
    } else {
        vec![url.to_string(), mirrored]
    }
}

/// The server of `url` could not be reached (connection or time-out, not an HTTP error).
pub fn unreachable(url: &str) {
    if let Some(usual) = usual_host(url) {
        let mut list = UNREACHABLE.lock().unwrap_or_else(|e| e.into_inner());
        if !list.iter().any(|(h, _)| *h == usual) {
            tracing::warn!("{usual} no responde: se usa su servidor alternativo");
            list.push((usual, Instant::now()));
        }
    }
}

/// `url` answered: if it is a usual host that was marked as down, it is trusted again.
pub fn reachable(url: &str) {
    if let Some(usual) = usual_host(url) {
        UNREACHABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(h, _)| *h != usual);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test: the memory of unreachable hosts is shared by the whole process.
    #[test]
    fn mirrors_are_tried_after_the_usual_host_and_first_once_it_failed() {
        let lib = "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar";
        let mirror = "https://maven2.fabricmc.net/net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar";
        assert_eq!(candidates(lib), vec![lib, mirror]);
        assert_eq!(
            candidates("https://meta.fabricmc.net/v2/versions/loader/1.21.1"),
            vec![
                "https://meta.fabricmc.net/v2/versions/loader/1.21.1",
                "https://meta2.fabricmc.net/v2/versions/loader/1.21.1"
            ]
        );

        unreachable(lib);
        assert_eq!(candidates(lib), vec![mirror, lib]);
        assert_eq!(
            candidates("https://maven.fabricmc.net")[0],
            "https://maven2.fabricmc.net"
        );
        // The other host is independent.
        assert_eq!(
            candidates("https://meta.fabricmc.net/v2/")[0],
            "https://meta.fabricmc.net/v2/"
        );

        reachable(lib);
        assert_eq!(candidates(lib), vec![lib, mirror]);
    }

    #[test]
    fn other_servers_have_no_mirror() {
        for url in [
            "https://libraries.minecraft.net/a.jar",
            "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
            "http://maven.fabricmc.net/a.jar", // only https is rewritten
            "https://evil.example/maven.fabricmc.net/a.jar",
            "https://maven.fabricmc.net.evil.example/a.jar",
        ] {
            assert_eq!(candidates(url), vec![url], "{url}");
        }
    }
}
