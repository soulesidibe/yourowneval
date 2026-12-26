//! Writes the files of the tool so that a crash or two runs at the same
//! time never leave a damaged file. On macOS and Linux, only the user can
//! read them.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

/// Writes `bytes` to a new file beside `path`, then puts it in the place of
/// `path`. A rename is atomic, so `path` always holds the old file or the
/// whole new file. The new file is private from its creation.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".new-{}", std::process::id()));
    let new = path.with_file_name(name);
    let result = private(OpenOptions::new().write(true).create(true).truncate(true))
        .open(&new)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            // The data must be on the disk before the rename, or a crash can
            // leave an empty file in the place of the old one.
            file.sync_all()
        })
        .and_then(|()| fs::rename(&new, path));
    if result.is_err() {
        let _ = fs::remove_file(&new);
    }
    result
}

/// The options of a new file that only the user can read and write.
fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    options
}

/// Creates `folder` and the missing folders above it, that only the user can
/// open. `~/.yourowneval` is made private also when it exists, as an older
/// version created it for all, but a folder that the user named keeps its
/// rights.
pub fn create_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)?;
    #[cfg(unix)]
    if crate::paths::default_tool_home().as_deref() == Some(folder) {
        use std::os::unix::fs::PermissionsExt;
        let open = fs::metadata(folder).map(|m| m.permissions().mode() & 0o077 != 0);
        // The files are saved also when the rights cannot be set.
        if open.unwrap_or(false) {
            let _ = fs::set_permissions(folder, fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

/// A lock on the files of the tool, held until it is dropped. Only one run
/// at a time reads and writes them.
#[derive(Debug)]
pub struct Lock {
    path: PathBuf,
}

/// A lock file older than this was left by a run that crashed.
const STALE: Duration = Duration::from_secs(120);
/// How long to wait for another run.
const WAIT: Duration = Duration::from_secs(30);
/// How long Windows can refuse a lock file that another run just removed. It
/// gives the same error for a folder that nobody can write, so this is short.
const REFUSED: Duration = Duration::from_secs(5);

impl Lock {
    pub fn new(folder: &Path) -> io::Result<Lock> {
        let path = folder.join("yourowneval.lock");
        let start = SystemTime::now();
        let mut refused: Option<SystemTime> = None;
        loop {
            match private(OpenOptions::new().write(true).create_new(true)).open(&path) {
                Ok(_) => return Ok(Lock { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => refused = None,
                Err(error)
                    if cfg!(windows)
                        && error.kind() == io::ErrorKind::PermissionDenied
                        && refused
                            .get_or_insert_with(SystemTime::now)
                            .elapsed()
                            .unwrap_or_default()
                            < REFUSED => {}
                Err(error) => return Err(error),
            }
            let age = fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|time| time.elapsed().ok());
            if age.is_some_and(|age| age > STALE) {
                let _ = fs::remove_file(&path);
                continue;
            }
            if start.elapsed().unwrap_or_default() > WAIT {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "another yourowneval is still running",
                ));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests;
