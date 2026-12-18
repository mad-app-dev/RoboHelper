//! The files the application keeps, all in one directory.

use std::io;
use std::path::{Path, PathBuf};

pub const SETTINGS: &str = "settings.json";
pub const BUTTONS: &str = "buttons.json";
pub const IMAGE_BUTTONS: &str = "image-buttons.json";
pub const SERVICES: &str = "services.json";

#[derive(Debug, Clone)]
pub struct Storage {
    directory: PathBuf,
}

impl Storage {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn exists(&self, name: &str) -> bool {
        self.directory.join(name).exists()
    }

    pub fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.directory.join(name)).ok()
    }

    /// Replaces the file as a whole: an interrupted write leaves the old one.
    pub fn write(&self, name: &str, contents: &str) -> io::Result<()> {
        std::fs::create_dir_all(&self.directory)?;
        let temporary = self.directory.join(format!("{name}.tmp"));
        std::fs::write(&temporary, contents)?;
        #[cfg(unix)]
        {
            // The services file may hold a key that could not be encrypted.
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&temporary, self.directory.join(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_reads_back() {
        let directory = std::env::temp_dir().join(format!("robo-core-test-{}", std::process::id()));
        let storage = Storage::new(&directory);
        assert_eq!(storage.read(SETTINGS), None);
        assert!(!storage.exists(SETTINGS));
        storage.write(SETTINGS, "one").unwrap();
        storage.write(SETTINGS, "two").unwrap();
        assert_eq!(storage.read(SETTINGS).as_deref(), Some("two"));
        std::fs::remove_dir_all(directory).unwrap();
    }
}
