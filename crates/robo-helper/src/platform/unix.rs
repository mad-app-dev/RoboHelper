//! What Linux and macOS do alike.

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

use crate::platform::{data_directory, RemoteCommand};

/// Marks a key kept in the system's keyring.
const KEPT: &str = "keyring:";
/// The form keys exported on Windows have.
const WINDOWS_PROTECTED: &str = "dpapi:";
const SERVICE: &str = "RoboHelper";

fn entry(service: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(SERVICE, service)
        .map_err(|error| log::warn!("the keyring is not available: {error}"))
        .ok()
}

/// The form a service key is stored in: a reference to the keyring, or the key itself
/// when there is none.
pub fn protect(service: &str, plain: &str) -> String {
    let Some(entry) = entry(service) else {
        return plain.into();
    };
    if plain.is_empty() {
        let _ = entry.delete_credential();
        return String::new();
    }
    match entry.set_password(plain) {
        Ok(()) => format!("{KEPT}{service}"),
        Err(error) => {
            log::warn!("the key is stored unprotected: {error}");
            plain.into()
        }
    }
}

pub fn reveal(service: &str, stored: &str) -> String {
    if stored.starts_with(WINDOWS_PROTECTED) {
        log::warn!("a key protected by Windows has to be entered again");
        return String::new();
    }
    // The name it was saved under: a service may have been renamed since.
    let Some(saved_as) = stored.strip_prefix(KEPT) else {
        return stored.into();
    };
    entry(if saved_as.is_empty() {
        service
    } else {
        saved_as
    })
    .and_then(|entry| {
        entry
            .get_password()
            .map_err(|error| log::warn!("a key could not be read: {error}"))
            .ok()
    })
    .unwrap_or_default()
}

fn socket_path() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(data_directory)
        .join("robohelper.sock")
}

/// Passes the command to a running instance and returns `false`, or starts listening for
/// the commands of later ones.
pub fn single_instance(
    command: Option<RemoteCommand>,
    on_command: impl Fn(RemoteCommand) + Send + 'static,
) -> bool {
    let path = socket_path();
    if let Ok(mut stream) = UnixStream::connect(&path) {
        if let Some(command) = command {
            if let Err(error) = writeln!(stream, "{}", command.name()) {
                log::error!("the running instance could not be told: {error}");
            }
        }
        return false;
    }
    // Nobody answers: whatever is there was left by an instance that did not end cleanly.
    let _ = std::fs::remove_file(&path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(error) => {
            log::warn!("commands cannot be received: {error}");
            return true;
        }
    };
    let spawned = std::thread::Builder::new()
        .name("commands".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_ok() {
                    if let Some(command) = RemoteCommand::by_name(line.trim()) {
                        on_command(command);
                    }
                }
            }
        });
    if let Err(error) = spawned {
        log::warn!("commands cannot be received: {error}");
    }
    true
}
