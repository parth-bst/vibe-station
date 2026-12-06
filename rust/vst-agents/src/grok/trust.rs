//! Pre-trust the session cwd in grok's `trusted_folders.toml` (Decision 5).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// `GROK_HOME` or `~/.grok`.
pub fn grok_home() -> PathBuf {
    if let Ok(v) = std::env::var("GROK_HOME") {
        let t = v.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    crate::home::home_dir().join(".grok")
}

fn folder_block(key: &str, decided_at: i64) -> String {
    format!(
        "[folders.\"{key}\"]\ntrusted = true\ndecided_at = {decided_at}\n"
    )
}

/// Write `folders.<abs cwd>.trusted = true` with `decided_at` (unix seconds).
pub fn ensure_trusted(cwd: &Path) -> std::io::Result<()> {
    let abs = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let key = abs.to_string_lossy().into_owned();
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = grok_home().join("trusted_folders.toml");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let decided = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let mut body = std::fs::read_to_string(&path).unwrap_or_default();
    let needle = format!("[folders.\"{key}\"]");
    if body.contains(&needle) {
        return Ok(());
    }
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    body.push_str(&folder_block(&key, decided));
    std::fs::write(path, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn grok_trust_second_folder_keeps_first() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let first = home.path().join("proj-a");
        let second = home.path().join("proj-b");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();

        let prev = std::env::var_os("GROK_HOME");
        std::env::set_var("GROK_HOME", home.path());
        ensure_trusted(&first).unwrap();
        ensure_trusted(&second).unwrap();

        let raw = std::fs::read_to_string(home.path().join("trusted_folders.toml")).unwrap();
        assert!(raw.contains("proj-a"));
        assert!(raw.contains("proj-b"));

        if let Some(p) = prev {
            std::env::set_var("GROK_HOME", p);
        } else {
            std::env::remove_var("GROK_HOME");
        }
    }
}