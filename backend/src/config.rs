//! Application configuration constants.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Maximum timer value in seconds (1 hour).
pub const TIMER_MAX_SECONDS: i64 = 3600;

/// APNS sandbox host. Use `https://api.push.apple.com` for production.
pub const APNS_HOST: &str = "https://api.sandbox.push.apple.com";
pub const APNS_TEAM_ID: &str = "WVCM8HLGRN";
pub const APNS_BUNDLE_ID: &str = "dev.bytealigned.DeathsDoor";

/// The folder that holds `static/` and `assets/`: `DEATHS_DOOR_RESOURCES` if set,
/// else the current folder, `../share/deaths-door` beside an installed program, or
/// the source tree, whichever has them.
pub fn resource_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Some(dir) = std::env::var_os("DEATHS_DOOR_RESOURCES") {
            return dir.into();
        }
        let installed = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.parent()?.join("share/deaths-door")));
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        [Some(PathBuf::from(".")), installed]
            .into_iter()
            .flatten()
            .find(|dir| dir.join("static/icons").is_dir())
            .unwrap_or(source)
    })
}

/// Candidate glob patterns for the APNS auth key, in priority order.
pub fn apns_key_globs() -> Vec<PathBuf> {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut globs = vec![
        // backend/keys/AuthKey_*.p8
        crate_root.join("keys").join("AuthKey_*.p8"),
    ];
    // Repo-root keys/AuthKey_*.p8 (where the key has historically lived).
    if let Some(repo_root) = crate_root.parent() {
        globs.push(repo_root.join("keys").join("AuthKey_*.p8"));
    }
    globs
}
