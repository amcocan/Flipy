//! Notices when the app is replaced, moved or deleted while it runs.
//!
//! macOS checks permissions against the app on disk. Once that no longer
//! matches this process, an active event tap can lose its access and hold up
//! all pointer input, so Flipy has to let go and quit.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// The file this process was started from.
pub struct Executable {
    path: PathBuf,
    id: (u64, u64),
}

impl Executable {
    /// Call at startup, before anything can replace the file.
    pub fn current() -> Option<Self> {
        Self::at(std::env::current_exe().ok()?)
    }

    fn at(path: PathBuf) -> Option<Self> {
        let id = file_id(&path)?;
        Some(Self { path, id })
    }

    /// True if the file is gone or a different one is in its place.
    pub fn was_replaced(&self) -> bool {
        file_id(&self.path) != Some(self.id)
    }
}

fn file_id(path: &Path) -> Option<(u64, u64)> {
    let meta = path.metadata().ok()?;
    Some((meta.dev(), meta.ino()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn notices_replacement_and_removal() {
        let path = std::env::temp_dir().join(format!("flipy-exe-test-{}", std::process::id()));
        let new = path.with_extension("new");
        fs::write(&path, "old").unwrap();
        let exe = Executable::at(path.clone()).unwrap();
        assert!(!exe.was_replaced());

        fs::write(&new, "new").unwrap();
        fs::rename(&new, &path).unwrap();
        assert!(exe.was_replaced());

        let exe = Executable::at(path.clone()).unwrap();
        assert!(!exe.was_replaced());
        fs::remove_file(&path).unwrap();
        assert!(exe.was_replaced());
    }
}
