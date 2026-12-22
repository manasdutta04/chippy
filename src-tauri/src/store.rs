//! What survives a restart: this laptop's key and the list of paired laptops. Never clips.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use chippy_net::{Peer, PeerStatus, SecretKey};
use tauri::{AppHandle, Manager};
use tracing_subscriber::EnvFilter;

const SERVICE: &str = "io.github.manasdutta04.chippy";
const KEY: &str = "laptop key";

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("the system keychain is not available ({0})")]
    Keychain(#[from] keyring::Error),
    #[error("this laptop's key in the system keychain is damaged")]
    Damaged,
}

/// This laptop's key, made on first use.
pub fn secret_key() -> Result<SecretKey, KeyError> {
    let entry = keyring::Entry::new(SERVICE, KEY)?;
    match entry.get_secret() {
        Ok(bytes) => {
            let bytes: [u8; 32] = bytes.try_into().map_err(|_| KeyError::Damaged)?;
            Ok(SecretKey::from_bytes(&bytes))
        }
        // Only when there is none. Replacing a key that cannot be read would undo pairing.
        Err(keyring::Error::NoEntry) => {
            let key = SecretKey::generate();
            entry.set_secret(&key.to_bytes())?;
            Ok(key)
        }
        Err(error) => Err(error.into()),
    }
}

fn peers_path(app: &AppHandle) -> Option<PathBuf> {
    let folder = app.path().app_config_dir().ok()?;
    Some(folder.join("laptops.json"))
}

pub fn load_peers(app: &AppHandle) -> Vec<Peer> {
    peers_path(app).map_or_else(Vec::new, |path| read_peers(&path))
}

fn read_peers(path: &Path) -> Vec<Peer> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                tracing::error!(%error, "could not read the paired laptops");
            }
            return Vec::new();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        tracing::error!("the list of paired laptops is damaged, starting without it");
        Vec::new()
    })
}

fn write_peers(path: &Path, peers: &[Peer]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Replaced in one step, so a crash cannot leave half a file.
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(peers)?)?;
    fs::rename(&temporary, path)
}

/// Writes the list when it changes, which is far less often than the status does.
pub struct PeerSaver {
    path: Option<PathBuf>,
    saved: Mutex<Vec<Peer>>,
}

impl PeerSaver {
    pub fn new(app: &AppHandle, saved: Vec<Peer>) -> Self {
        PeerSaver {
            path: peers_path(app),
            saved: Mutex::new(saved),
        }
    }

    pub fn save(&self, status: &[PeerStatus]) {
        let peers: Vec<Peer> = status.iter().map(|status| status.peer.clone()).collect();
        let mut saved = self.saved.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(path) = self.path.as_ref().filter(|_| *saved != peers) else {
            return;
        };
        match write_peers(path, &peers) {
            Ok(()) => *saved = peers,
            Err(error) => tracing::error!(%error, "could not save the paired laptops"),
        }
    }
}

/// Logs what Chippy does, never what is copied. Replaced on each start. Other libraries are
/// left out, because their logs contain addresses and keys.
pub fn start_log(app: &AppHandle) {
    let Ok(folder) = app.path().app_log_dir() else {
        return;
    };
    let file =
        fs::create_dir_all(&folder).and_then(|()| fs::File::create(folder.join("chippy.log")));
    if let Ok(file) = file {
        let filter = "off,chippy=info,chippy_clipboard=info,chippy_net=info,chippy_sync=info";
        let _ = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new(filter))
            .with_ansi(false)
            .with_writer(Mutex::new(file))
            .try_init();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_laptops_survive_a_restart() {
        let folder = std::env::temp_dir().join(format!("chippy-test-{}", std::process::id()));
        let path = folder.join("laptops.json");
        assert!(read_peers(&path).is_empty());
        let peers = vec![Peer {
            id: SecretKey::generate().public(),
            name: "MacBook".into(),
        }];
        write_peers(&path, &peers).unwrap();
        write_peers(&path, &peers).unwrap();
        assert_eq!(read_peers(&path), peers);
        fs::write(&path, "{ damaged").unwrap();
        assert!(read_peers(&path).is_empty());
        fs::remove_dir_all(&folder).unwrap();
    }
}
