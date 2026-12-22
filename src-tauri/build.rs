use tauri_build::{AppManifest, Attributes};

/// Everything a window can ask for. Without this list, any window could call any command.
const COMMANDS: &[&str] = &[
    "watch_pairing",
    "start_pairing",
    "close_pairing",
    "join_nearby",
    "copy_invitation",
    "accept_invitation",
    "watch_panel",
    "set_panel_height",
    "hide_panel",
    "read_clip",
    "copy_clip",
    "paste_clip",
    "remove_clip",
    "undo_remove",
    "set_paused",
    "dismiss_too_large",
    "add_laptop",
    "open_settings",
    "quit_chippy",
    "watch_settings",
    "close_settings",
    "rename_laptop",
    "set_flavour",
    "remove_laptop",
    "set_shortcut",
    "open_apps",
    "ignore_app",
    "clear_history",
    "set_start_at_login",
    "set_theme",
    "open_system_settings",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(Attributes::new().app_manifest(manifest))?;
    Ok(())
}
