//! Proves that the memory used by the reader does not grow with the size of
//! a log file. The allocator of this test binary counts the bytes in use.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use yourowneval_core::logs::{Timestamp, read};

struct Counting;

static IN_USE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            let now = IN_USE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        IN_USE.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const MB: u64 = 1024 * 1024;

/// Writes a log of about `size` bytes. Most lines are of types that give no
/// event, as in real logs, plus 100 answers and one line of 5 MB.
fn write_log(path: &Path, size: u64) {
    let mut out = BufWriter::new(File::create(path).unwrap());
    let user_text = "a".repeat(8 * 1024);
    let thinking = "b".repeat(32 * 1024);
    let mut written = 0;
    let mut n = 0u64;
    while written < size {
        let line = match n % 4 {
            0 | 1 => format!(
                r#"{{"type":"user","uuid":"u{n}","timestamp":"2026-12-01T10:00:00Z","message":{{"role":"user","content":"{user_text}"}}}}"#
            ),
            2 => format!(
                r#"{{"type":"assistant","uuid":"u{n}","timestamp":"2026-12-01T10:00:00Z","message":{{"model":"claude-opus-5-5","content":[{{"type":"thinking","thinking":"{thinking}"}}]}}}}"#
            ),
            _ if n < 400 => format!(
                r#"{{"type":"assistant","uuid":"u{n}","timestamp":"2026-12-01T10:00:00Z","message":{{"model":"claude-opus-5-5","content":[{{"type":"text","text":"Answer {n}."}}]}}}}"#
            ),
            _ => format!(
                r#"{{"type":"progress","uuid":"u{n}","timestamp":"2026-12-01T10:00:00Z","data":"{thinking}"}}"#
            ),
        };
        writeln!(out, "{line}").unwrap();
        written += line.len() as u64 + 1;
        n += 1;
        if n == 10 {
            let big = "c".repeat(5 * MB as usize);
            let line = format!(
                r#"{{"type":"assistant","uuid":"big","timestamp":"2026-12-01T10:00:00Z","message":{{"model":"claude-opus-5-5","content":[{{"type":"thinking","thinking":"{big}"}}]}}}}"#
            );
            writeln!(out, "{line}").unwrap();
            written += line.len() as u64 + 1;
        }
    }
    out.flush().unwrap();
}

struct Measure {
    file_mb: u64,
    peak_mb: f64,
    events: usize,
    seconds: f64,
}

fn measure(dir: &Path, size: u64) -> Measure {
    let root = dir.join(format!("root-{}", size / MB));
    fs::create_dir_all(root.join("-work-app")).unwrap();
    let file = root.join("-work-app/s1.jsonl");
    write_log(&file, size);
    let file_mb = fs::metadata(&file).unwrap().len() / MB;

    let now = UNIX_EPOCH
        + Duration::from_millis(Timestamp::parse("2026-12-24T00:00:00Z").unwrap().0 as u64);
    let before = IN_USE.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    let start = Instant::now();
    let logs = read(&root, 30, now).unwrap();
    let seconds = start.elapsed().as_secs_f64();
    let peak = PEAK.load(Ordering::Relaxed) - before;
    assert_eq!(logs.stats.damaged_lines, 0);
    Measure {
        file_mb,
        peak_mb: peak as f64 / MB as f64,
        events: logs.events.len(),
        seconds,
    }
}

#[test]
#[ignore = "writes 220 MB of logs to the temporary folder and takes some seconds"]
fn memory_does_not_grow_with_the_size_of_the_file() {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("yourowneval-memory-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let small = measure(&dir, 20 * MB);
    let large = measure(&dir, 200 * MB);
    let _ = fs::remove_dir_all(&dir);

    for m in [&small, &large] {
        println!(
            "file {} MB: peak memory {:.1} MB, {} events, {:.2} s",
            m.file_mb, m.peak_mb, m.events, m.seconds
        );
    }
    assert_eq!(small.events, large.events);
    // The longest line is 5 MB, and the reader holds it about twice: once as
    // bytes and once as parsed text.
    assert!(large.peak_mb < 32.0, "peak {:.1} MB", large.peak_mb);
    assert!(
        large.peak_mb < small.peak_mb * 1.5,
        "peak grew from {:.1} MB to {:.1} MB",
        small.peak_mb,
        large.peak_mb
    );
}
