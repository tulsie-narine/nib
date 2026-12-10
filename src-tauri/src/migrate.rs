//! One-time move of data saved under the app's old identifier.
//!
//! Nib used to run as `com.kitn.grammar-lol`, the ID of the project it was
//! forked from; it now has its own, `app.nib.desktop`. Settings, the
//! dictionary, fix history and the intro flag live in folders named after the
//! ID, so copy them across the first time the new ID runs. API keys live in
//! Credential Manager and don't depend on the ID.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const OLD_ID: &str = "com.kitn.grammar-lol";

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
