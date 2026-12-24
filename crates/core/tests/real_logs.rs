//! Reads the real logs of this computer and prints only counts and the time,
//! never a path or a part of a line. Run it with:
//!
//! ```text
//! cargo test --release -p yourowneval_core --test real_logs -- --ignored --nocapture
//! ```

use std::time::{Instant, SystemTime};

use yourowneval_core::logs::read;
use yourowneval_core::paths::log_root;

#[test]
#[ignore = "reads the real Claude Code logs of this computer"]
fn reads_the_real_logs() {
    let root = log_root().unwrap();
    let start = Instant::now();
    let logs = read(&root, 36_500, SystemTime::now()).unwrap();
    let seconds = start.elapsed().as_secs_f64();
    println!("Read {} files in {seconds:.1} s.", logs.stats.files);
    println!("Events: {}.", logs.events.len());
    println!("{:?}", logs.stats);
    for warning in logs.warnings.iter().take(20) {
        println!("{warning}");
    }
}
