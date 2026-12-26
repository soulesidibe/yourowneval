use std::fs;
use std::time::{Duration, SystemTime};

use super::*;

fn folder(name: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("yourowneval-files-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn write_replaces_the_file_and_leaves_nothing_else() {
    let dir = folder("write");
    let path = dir.join("totals.json");
    fs::write(&path, "old").unwrap();
    write(&path, b"new").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_lock_waits_for_the_other_and_is_removed_when_dropped() {
    let dir = folder("lock");
    let first = Lock::new(&dir).unwrap();
    let path = dir.clone();
    let second = std::thread::spawn(move || Lock::new(&path).map(drop));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!second.is_finished());
    drop(first);
    second.join().unwrap().unwrap();
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_lock_left_by_a_crash_is_taken() {
    let dir = folder("stale");
    let file = fs::File::create(dir.join("yourowneval.lock")).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(600))
        .unwrap();
    drop(Lock::new(&dir).unwrap());
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_a_written_file_and_the_lock() {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder("rights");
    let path = dir.join("totals.json");
    write(&path, b"new").unwrap();
    assert_eq!(mode(&path), 0o600);
    // An old file that others could read is replaced by a private one.
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    write(&path, b"newer").unwrap();
    assert_eq!(mode(&path), 0o600);
    let lock = Lock::new(&dir).unwrap();
    assert_eq!(mode(&dir.join("yourowneval.lock")), 0o600);
    drop(lock);
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn only_the_user_can_open_a_created_folder() {
    let dir = folder("create");
    let new = dir.join("a").join("b");
    create_folder(&new).unwrap();
    assert_eq!(mode(&dir.join("a")), 0o700);
    assert_eq!(mode(&new), 0o700);
    // A folder that is not the default one keeps its rights.
    let mine = dir.join("mine");
    fs::create_dir(&mine).unwrap();
    let before = mode(&mine);
    create_folder(&mine).unwrap();
    assert_eq!(mode(&mine), before);
    fs::remove_dir_all(&dir).unwrap();
}
