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
