//! Symbolic links for the tests, on each system.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// `relative`, with `/` between its parts, below `base`. Each part is
/// joined alone, so that on Windows the path has `\` only: there, a link
/// target with `/` may not open.
pub fn below(base: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

/// What a link points to. Windows makes each with its own function, and
/// the target can be missing, so the test tells it.
#[derive(Clone, Copy)]
pub enum To {
    Folder,
    File,
}

#[cfg(unix)]
pub fn symlink(target: &Path, link: &Path, _to: To) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
pub fn symlink(target: &Path, link: &Path, to: To) -> io::Result<()> {
    match to {
        To::Folder => std::os::windows::fs::symlink_dir(target, link),
        To::File => std::os::windows::fs::symlink_file(target, link),
    }
}

/// Whether this computer permits symbolic links, tried in `folder`.
///
/// Windows permits them only to an administrator or in developer mode, and
/// else fails with error 1314. Then the test stops without a failure, so
/// that a person can run the tests on their own computer. The public CI
/// sets `CI`, and there it fails, so that no link test is left out without
/// a sign.
pub fn links_permitted(folder: &Path) -> bool {
    let probe = folder.join("probe");
    match symlink(Path::new("missing"), &probe, To::File) {
        Ok(()) => {
            fs::remove_file(&probe).unwrap();
            true
        }
        Err(error)
            if cfg!(windows)
                && error.raw_os_error() == Some(1314)
                && std::env::var_os("CI").is_none() =>
        {
            // Not println: the test harness keeps that output, so the person
            // would not see it.
            let _ = writeln!(
                io::stderr(),
                "Link test skipped: Windows permits symbolic links only in developer mode or to an administrator."
            );
            false
        }
        Err(error) => panic!("Cannot make a symbolic link: {error}"),
    }
}
