use tauri_build::{AppManifest, Attributes};

/// Everything a window can ask for. Without this list, any window could call any command.
const COMMANDS: &[&str] = &[
    "watch_pairing",
    "start_pairing",
    "close_pairing",
    "join_nearby",
    "copy_invitation",
    "accept_invitation",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(Attributes::new().app_manifest(manifest))?;
    Ok(())
}
