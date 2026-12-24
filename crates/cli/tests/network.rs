//! The tool has no network code: no crate for network access is in the
//! dependencies, and no source file uses the network types of the standard
//! library.

use std::fs;
use std::path::{Path, PathBuf};

/// Crates that open network connections, or that exist only to help other
/// crates do it. The list cannot be complete, so the test also reads the
/// sources.
const NETWORK_CRATES: &[&str] = &[
    "actix-web",
    "async-std",
    "attohttpc",
    "awc",
    "axum",
    "curl",
    "curl-sys",
    "ehttp",
    "h2",
    "h3",
    "hickory-resolver",
    "http",
    "hyper",
    "hyper-util",
    "isahc",
    "lettre",
    "minreq",
    "mio",
    "native-tls",
    "openssl",
    "openssl-sys",
    "quinn",
    "reqwest",
    "rustls",
    "socket2",
    "ssh2",
    "surf",
    "tokio",
    "tonic",
    "trust-dns-resolver",
    "tungstenite",
    "ureq",
    "warp",
    "websocket",
];

/// The names of the packages in a `Cargo.lock` that are network crates.
fn network_crates(lock: &str) -> Vec<String> {
    lock.lines()
        .filter_map(|line| line.strip_prefix("name = "))
        .map(|name| name.trim_matches('"').to_string())
        .filter(|name| NETWORK_CRATES.contains(&name.as_str()))
        .collect()
}

fn workspace() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
}

/// `Cargo.lock` holds every crate of the build, for every platform.
#[test]
fn no_network_crate_is_in_the_dependencies() {
    let lock = fs::read_to_string(workspace().join("Cargo.lock")).unwrap();
    assert!(
        lock.contains("name = \"yourowneval_core\""),
        "not the lock file"
    );
    assert_eq!(network_crates(&lock), Vec::<String>::new());
}

#[test]
fn a_network_crate_in_the_lock_file_is_found() {
    let lock =
        "[[package]]\nname = \"serde\"\n\n[[package]]\nname = \"reqwest\"\nversion = \"0.12.0\"\n";
    assert_eq!(network_crates(lock), vec!["reqwest".to_string()]);
}

/// Every `.rs` file under `folder`.
fn rust_files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
    found
}

#[test]
fn no_source_file_uses_the_network() {
    let mut files = 0;
    for name in ["core", "cli"] {
        for path in rust_files(&workspace().join("crates").join(name).join("src")) {
            files += 1;
            let text = fs::read_to_string(&path).unwrap();
            for word in ["std::net", "TcpStream", "TcpListener", "UdpSocket"] {
                assert!(!text.contains(word), "{} uses {word}", path.display());
            }
        }
    }
    assert!(files > 10, "the sources were not found");
}
