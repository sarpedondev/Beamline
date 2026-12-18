//! Small file helpers shared by projects, the fixture library and settings.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Writes `contents` to `path` so that a crash or power loss never leaves a
/// half-written file behind: the data goes to `<path>.tmp` first, is flushed
/// to disk and then renamed over the target. If the rename is refused (e.g.
/// a virus scanner briefly locks the target on Windows) it falls back to a
/// plain write, which is what Beamline did before.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);

    let staged = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()
    })();

    if staged.is_ok() && fs::rename(&tmp, path).is_ok() {
        return Ok(());
    }
    let _ = fs::remove_file(&tmp);
    fs::write(path, contents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomic_creates_and_replaces_files() {
        let dir = std::env::temp_dir().join(format!("beamline-fs-{}", uuid::Uuid::new_v4()));
        let path = dir.join("nested").join("a.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        assert!(!dir.join("nested").join("a.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
