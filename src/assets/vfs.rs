//! Cross-platform synchronous asset reads: direct filesystem on native targets,
//! in-memory VFS seeded by the web loader on `wasm32`.

use std::path::Path;

#[cfg(target_arch = "wasm32")]
mod web_vfs {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::RwLock;

    use wasm_bindgen::prelude::*;

    static FILES: RwLock<Option<HashMap<String, Vec<u8>>>> = RwLock::new(None);

    pub fn normalize(path: &Path) -> String {
        let raw = path.to_string_lossy().replace('\\', "/");
        let s = raw.trim_start_matches("./");
        let s = s.strip_prefix("vfs/").unwrap_or(s);
        let s = s.strip_prefix("assets/local/").unwrap_or(s);
        s.trim_start_matches('/').to_owned()
    }

    pub fn exists(path: &Path) -> bool {
        let key = normalize(path);
        FILES
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|m| m.contains_key(&key)))
            .unwrap_or(false)
    }

    pub fn get(path: &Path) -> Result<Vec<u8>, String> {
        let key = normalize(path);
        let guard = FILES.read().map_err(|_| "VFS lock poisoned".to_string())?;
        guard
            .as_ref()
            .and_then(|map| map.get(&key).cloned())
            .ok_or_else(|| format!("VFS missing asset: {key}"))
    }

    /// Registers one unpacked asset file into the browser in-memory VFS before
    /// `start_game()` boots Bevy.
    #[wasm_bindgen]
    pub fn register_vfs_file(path: &str, data: &[u8]) {
        let key = normalize(Path::new(path));
        if let Ok(mut guard) = FILES.write() {
            let map = guard.get_or_insert_with(HashMap::new);
            map.insert(key, data.to_vec());
        }
    }

    /// Number of files currently registered in the browser VFS.
    #[wasm_bindgen]
    pub fn vfs_file_count() -> usize {
        FILES
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(HashMap::len))
            .unwrap_or(0)
    }
}

/// Returns `true` if `path` exists on disk (native) or in the browser VFS (`wasm32`).
pub fn exists(path: &Path) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_vfs::exists(path)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        path.exists()
    }
}

/// Reads an asset file's raw bytes from disk (native) or browser VFS (`wasm32`).
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_vfs::get(path)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
    }
}

/// Reads an asset file as UTF-8 text from disk (native) or browser VFS (`wasm32`).
pub fn read_string(path: &Path) -> Result<String, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let bytes = web_vfs::get(path)?;
        String::from_utf8(bytes).map_err(|e| format!("invalid UTF-8 in {}: {e}", path.display()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
    }
}
