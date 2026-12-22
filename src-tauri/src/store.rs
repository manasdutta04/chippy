//! What survives a restart: this laptop's key, the paired laptops and the settings. Never
//! clips.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use chippy_net::{Peer, PeerStatus, SecretKey};
use serde::{Serialize, de::DeserializeOwned};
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
    key_in(&keyring::Entry::new(SERVICE, KEY)?)
}

fn key_in(entry: &keyring::Entry) -> Result<SecretKey, KeyError> {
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

pub fn path(app: &AppHandle, file: &str) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join(file))
}

/// `None` if there is no such file yet. The error never quotes what is in the file.
pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not in the expected form"))
}

pub fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Replaced in one step, so a crash cannot leave half a file.
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&temporary, path)
}

fn peers_path(app: &AppHandle) -> Option<PathBuf> {
    path(app, "laptops.json")
}

/// Whether a laptop was ever paired here. The list is first written then.
pub fn has_paired_before(app: &AppHandle) -> bool {
    peers_path(app).is_some_and(|path| path.exists())
}

pub fn load_peers(app: &AppHandle) -> Vec<Peer> {
    let peers = peers_path(app).map_or(Ok(None), |path| read(&path));
    peers.map_or_else(
        |error| {
            tracing::error!(%error, "could not read the paired laptops, starting without them");
            Vec::new()
        },
        Option::unwrap_or_default,
    )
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
        match write(path, &peers) {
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
    use chippy_sync::{App, Rules};

    use super::*;

    #[test]
    fn laptops_and_rules_survive_a_restart() {
        let folder = std::env::temp_dir().join(format!("chippy-test-{}", std::process::id()));
        let path = folder.join("laptops.json");
        assert!(read::<Vec<Peer>>(&path).unwrap().is_none());
        let peers = vec![Peer {
            id: SecretKey::generate().public(),
            name: "MacBook".into(),
        }];
        write(&path, &peers).unwrap();
        write(&path, &peers).unwrap();
        assert_eq!(read(&path).unwrap(), Some(peers));

        let mut rules = Rules::default();
        rules.paused = true;
        rules.set_ignored(&App::new("notes.exe", "Notes"), true);
        rules.set_ignored(&App::new("KeePassXC.exe", "KeePassXC"), false);
        write(&path, &rules).unwrap();
        assert_eq!(read(&path).unwrap(), Some(rules));

        for damaged in ["{ damaged", "", "{\"paused\": \"secret\"}"] {
            fs::write(&path, damaged).unwrap();
            let error = read::<Rules>(&path).unwrap_err();
            assert!(!error.to_string().contains("secret"));
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    /// Uses the real keychain, under a name of its own that is removed again.
    #[test]
    fn the_key_stays_the_same_and_is_never_replaced() {
        struct Entry(keyring::Entry);
        impl Drop for Entry {
            fn drop(&mut self) {
                let _ = self.0.delete_credential();
            }
        }
        let name = format!("test {}", std::process::id());
        let entry = Entry(keyring::Entry::new(&format!("{SERVICE}.test"), &name).unwrap());
        let key = key_in(&entry.0).unwrap();
        assert_eq!(key_in(&entry.0).unwrap().to_bytes(), key.to_bytes());

        entry.0.set_secret(b"damaged").unwrap();
        let error = key_in(&entry.0).unwrap_err();
        assert!(matches!(error, KeyError::Damaged));
        assert_eq!(entry.0.get_secret().unwrap(), b"damaged");
    }
}
