//! One-time moves of data saved under names inherited from the project Nib
//! was forked from.
//!
//! - App data: settings, the dictionary, fix history and the intro flag live
//!   in folders named after the app ID, which changed to `app.nib.desktop`.
//!   They're copied across the first time the new ID runs.
//! - Credentials: API keys and the ChatGPT session moved to the `nib`
//!   service in Credential Manager. They're moved on every start until none
//!   are left under the old name.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Previous names, kept only so existing data can be found and moved.
const OLD_ID: &str = "com.kitn.grammar-lol";
const OLD_KEY_SERVICE: &str = "grammar-lol";

/// Credentials saved by earlier versions: one per API key, plus the ChatGPT
/// session, which is split into numbered chunks.
const KEY_USERS: &[&str] = &["anthropic-api-key", "openai-api-key", "chatgpt-plan-session"];
const SESSION_USER: &str = "chatgpt-plan-session";

/// Files in the roaming config folder.
const CONFIG_FILES: &[&str] = &[
    "prefs.json",
    "checker.json",
    "proofs.db",
    "proofs.db-wal",
    "proofs.db-shm",
    ".autostart-initialized",
];

/// Where the web view keeps localStorage (the intro flag).
const LOCAL_STORAGE: &str = r"EBWebView\Default\Local Storage";

/// Copy old data into the new folders, once. Runs before the web view and
/// database open, so nothing holds these files yet. Never deletes the old
/// folders, so a failed copy loses nothing.
pub fn from_old_identifier(new_id: &str) {
    let (Some(roaming), Some(local)) = (env_dir("APPDATA"), env_dir("LOCALAPPDATA")) else {
        return;
    };
    let new_config = roaming.join(new_id);
    if new_config.exists() {
        return; // already migrated, or a fresh install has run before
    }
    let old_config = roaming.join(OLD_ID);
    if !old_config.exists() {
        return; // nothing to bring over
    }

    if let Err(e) = copy_config(&old_config, &new_config) {
        eprintln!("[migrate] couldn't copy settings: {e}");
        return;
    }
    let old_storage = local.join(OLD_ID).join(LOCAL_STORAGE);
    if old_storage.exists() {
        if let Err(e) = copy_dir(&old_storage, &local.join(new_id).join(LOCAL_STORAGE)) {
            eprintln!("[migrate] couldn't copy web storage: {e}");
        }
    }
    eprintln!("[migrate] moved data from {OLD_ID} to {new_id}");
}

/// Move saved credentials from the old Credential Manager service to the new
/// one. An old entry is deleted only once its copy is saved, and an entry
/// already saved under the new name is never overwritten.
pub fn credentials(new_service: &str) {
    move_credentials(OLD_KEY_SERVICE, new_service);
}

fn move_credentials(old_service: &str, new_service: &str) {
    let chunk_prefix = format!("{SESSION_USER}-");
    let chunks = (0..).map(|i| format!("{chunk_prefix}{i}"));
    let users = KEY_USERS.iter().map(|u| u.to_string()).chain(chunks);
    for user in users {
        let Ok(old) = keyring::Entry::new(old_service, &user) else { continue };
        let Ok(secret) = old.get_password() else {
            // Session chunks are numbered from 0 with no gaps.
            if user.starts_with(&chunk_prefix) {
                break;
            }
            continue;
        };
        let Ok(new) = keyring::Entry::new(new_service, &user) else { continue };
        let saved = match new.get_password() {
            Ok(_) => true, // already moved, or saved fresh by this version
            Err(_) => new.set_password(&secret).is_ok(),
        };
        if saved {
            let _ = old.delete_credential();
        } else {
            eprintln!("[migrate] couldn't move credential {user}");
        }
    }
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

fn copy_config(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for name in CONFIG_FILES {
        let src = from.join(name);
        if src.exists() {
            fs::copy(&src, to.join(name))?;
        }
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else if entry.file_name() != "LOCK" {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses the real Credential Manager under throwaway service names.
    #[test]
    fn moves_credentials_and_keeps_newer_ones() {
        let (old, new) = ("nib-test-old", "nib-test-new");
        let set = |svc: &str, user: &str, v: &str| keyring::Entry::new(svc, user).unwrap().set_password(v).unwrap();
        let get = |svc: &str, user: &str| keyring::Entry::new(svc, user).unwrap().get_password().ok();
        set(old, "anthropic-api-key", "old-key");
        set(old, "chatgpt-plan-session", "chunks:2");
        set(old, "chatgpt-plan-session-0", "part0");
        set(old, "chatgpt-plan-session-1", "part1");
        set(old, "openai-api-key", "stale");
        set(new, "openai-api-key", "fresh");

        move_credentials(old, new);

        assert_eq!(get(new, "anthropic-api-key").as_deref(), Some("old-key"));
        assert_eq!(get(new, "chatgpt-plan-session-1").as_deref(), Some("part1"));
        assert_eq!(get(new, "openai-api-key").as_deref(), Some("fresh"));
        for user in ["anthropic-api-key", "openai-api-key", "chatgpt-plan-session", "chatgpt-plan-session-0", "chatgpt-plan-session-1"] {
            assert_eq!(get(old, user), None, "{user} left under the old name");
            let _ = keyring::Entry::new(new, user).unwrap().delete_credential();
        }
    }

    #[test]
    fn copies_nested_folders_but_not_lock_files() {
        let root = std::env::temp_dir().join(format!("nib-migrate-{}", std::process::id()));
        let from = root.join("from");
        fs::create_dir_all(from.join("leveldb")).unwrap();
        fs::write(from.join("leveldb").join("000003.log"), b"data").unwrap();
        fs::write(from.join("leveldb").join("LOCK"), b"").unwrap();

        let to = root.join("to");
        copy_dir(&from, &to).unwrap();
        assert_eq!(fs::read(to.join("leveldb").join("000003.log")).unwrap(), b"data");
        assert!(!to.join("leveldb").join("LOCK").exists());
        let _ = fs::remove_dir_all(root);
    }
}
