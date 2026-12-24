//! Random text must never make the shell splitter panic or hang.

use std::panic;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use yourowneval_core::shell::split;

/// A small xorshift generator, so that a failure can be replayed from its seed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Pieces that the splitter treats in a special way, so that random text
/// reaches each branch often.
#[rustfmt::skip]
const PIECES: &[&str] = &[
    " ", "\t", "\n", "\r", ";", ";;", "&", "&&", "|", "||", "|&", "(", ")", "((", "))", "{", "}",
    "{ ", " }", "'", "\"", "\\", "\\\n", "`", "$", "$(", "${", "$((", "$'", "<", ">", "<<", "<<-",
    "<<<", "<(", ">(", "&>", "2>&1", "#", "=", "+=", "A=1 ", "EOF", "\nEOF\n", "<<EOF\n",
    "<<'EOF'\n", "if ", "then ", "fi", "for ", "in ", "do ", "done", "case ", "esac", "function ",
    "() ", "!", "sudo ", "env ", "command ", "-v ", "time ", "nohup ", "exec ", "bash -c ",
    "sh -c '", "-u ", "--", "npx", "x", "é", "\u{0}", "\u{feff}", "😀",
];

fn random_text(random: &mut Random) -> String {
    let len = random.below(40);
    let mut text = String::new();
    for _ in 0..len {
        if random.below(8) == 0 {
            text.push(char::from_u32(random.below(0x11_0000) as u32).unwrap_or('?'));
        } else {
            text.push_str(PIECES[random.below(PIECES.len())]);
        }
    }
    text
}

#[test]
fn random_text_never_panics_or_hangs() {
    let (done, finished) = mpsc::channel();
    thread::spawn(move || {
        let mut failures = Vec::new();
        for seed in 1..=200_000u64 {
            let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let text = random_text(&mut random);
            if panic::catch_unwind(|| split(&text)).is_err() {
                failures.push(text);
            }
        }
        let _ = done.send(failures);
    });
    match finished.recv_timeout(Duration::from_secs(120)) {
        Ok(failures) => assert!(failures.is_empty(), "panics on: {failures:?}"),
        Err(_) => panic!("the splitter did not finish in time"),
    }
}
