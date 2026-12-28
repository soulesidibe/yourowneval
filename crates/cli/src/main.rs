use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, SystemTime};

use yourowneval_core::rules::{Check, Rule};
use yourowneval_core::text::clean;
use yourowneval_core::{logs, paths};

mod card;
mod init;
mod json;
mod layout;
mod list;
mod prompt;
mod report;
mod show;
mod totals;

/// Shows which rules of your CLAUDE.md were followed in your own Claude Code
/// logs. It sends nothing and reads only the files on this computer.
#[derive(Parser)]
#[command(name = "yourowneval", version)]
struct Cli {
    /// Folder that holds the Claude Code logs. Their counts are not saved in
    /// the weekly totals, as they can be the logs of another person. If your
    /// logs are always in another folder, set CLAUDE_CONFIG_DIR instead, as for
    /// Claude Code.
    #[arg(long, global = true, value_name = "FOLDER")]
    logs: Option<PathBuf>,

    /// Number of days to read, up to today.
    #[arg(
        long,
        global = true,
        value_name = "N",
        default_value_t = 30,
        value_parser = clap::value_parser!(u32).range(1..=36_500)
    )]
    days: u32,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Show which rules were followed and which were broken. This is the default.
    #[command(group(clap::ArgGroup::new("format").args(["markdown", "json"])))]
    Report {
        /// Print a Markdown table to paste in an issue or a post.
        #[arg(long)]
        markdown: bool,
        /// Print one JSON object for other tools.
        #[arg(long)]
        json: bool,
        /// Add the text of each rule to the Markdown or the JSON.
        #[arg(long, requires = "format")]
        with_rule_text: bool,
        /// Show the saved totals of all weeks, by model.
        #[arg(long, conflicts_with = "format")]
        all: bool,
        /// Make a picture of the report to share, a PNG of 1600 by 900
        /// pixels. It shows its words and asks before it writes the file. The
        /// main agent and the subagents are added together.
        #[arg(long, value_name = "FILE", conflicts_with_all = ["format", "all"])]
        card: Option<PathBuf>,
        /// The design of the picture.
        #[arg(long, value_enum, default_value_t = card::Design::Hooks, requires = "card")]
        style: card::Design,
        /// A light background instead of a dark one.
        #[arg(long, requires = "card")]
        light: bool,
        /// Write the picture without asking.
        #[arg(long, requires = "card")]
        yes: bool,
    },
    /// Suggest the rules of your rule files that can be checked.
    Init {
        /// Accept all suggestions without asking.
        #[arg(long)]
        yes: bool,
    },
    /// List the rules, with their numbers.
    Rules {
        /// List all the rules that are not checked yet, not only the first 10.
        #[arg(long, conflicts_with = "full")]
        all: bool,
        /// Print the full text of each rule and the id of each checked rule.
        #[arg(long)]
        full: bool,
    },
    /// Print a text for Claude Code, so that your Claude writes checks for
    /// the rules that are not checked. yourowneval itself sends nothing.
    Prompt,
    /// Show each break of one rule, newest first, with the text around it.
    Show {
        /// The number of the rule, as yourowneval rules shows it, or its id.
        rule: String,
        /// Number of breaks to show.
        #[arg(long, value_name = "N", default_value_t = 20)]
        limit: usize,
    },
}

fn main() -> ExitCode {
    // clap exits with code 2 on wrong arguments and 0 for help and version.
    let cli = Cli::parse();
    let style = Style {
        color: use_color(
            std::io::stdout().is_terminal(),
            std::env::var_os("NO_COLOR"),
        ) && console_colors(),
    };
    let default = Command::Report {
        markdown: false,
        json: false,
        with_rule_text: false,
        all: false,
        card: None,
        style: card::Design::Hooks,
        light: false,
        yes: false,
    };
    let result = match cli.command.unwrap_or(default) {
        Command::Report { all: true, .. } => {
            if cli.logs.is_some() {
                Cli::command()
                    .error(
                        clap::error::ErrorKind::ArgumentConflict,
                        "--all and --logs cannot be used together. \
                         The weekly totals hold only the logs of this computer.",
                    )
                    .exit();
            }
            paths().and_then(|(home, root)| totals::run(cli.days, &root, &home, style))
        }
        Command::Report {
            markdown,
            json,
            with_rule_text,
            all: false,
            card,
            style: design,
            light,
            yes,
        } => {
            let format = match (markdown, json, card) {
                (_, _, Some(file)) => report::Format::Card {
                    file,
                    design,
                    light,
                    yes,
                },
                (true, _, _) => report::Format::Markdown,
                (_, true, _) => report::Format::Json,
                _ => report::Format::Text,
            };
            paths().and_then(|(home, root)| {
                report::run(
                    cli.days,
                    cli.logs.as_deref().unwrap_or(&root),
                    // Logs of another folder can be of another person, so
                    // they never go in the weekly totals.
                    cli.logs.is_none(),
                    &home,
                    style,
                    format,
                    with_rule_text,
                )
            })
        }
        Command::Show { rule, limit } => paths().and_then(|(home, root)| {
            show::run(
                &rule,
                cli.days,
                limit,
                &cli.logs.unwrap_or(root),
                &home,
                style,
            )
        }),
        Command::Prompt => prompt::run(),
        Command::Init { yes } => init::run(yes, cli.logs, style).map(|()| String::new()),
        Command::Rules { all, full } => list::run(
            match (all, full) {
                (_, true) => list::Mode::Full,
                (true, _) => list::Mode::All,
                _ => list::Mode::Short,
            },
            style,
        ),
    };
    match result {
        Ok(text) => {
            let mut out = std::io::stdout().lock();
            if let Err(error) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
                eprintln!("{}", write_error(error));
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(message) => {
            // A message can quote rules.toml or a log. Its own lines are kept.
            let lines: Vec<String> = message.lines().map(clean).collect();
            eprintln!("{}", lines.join("\n"));
            ExitCode::FAILURE
        }
    }
}

/// The message for an error of the output. When the program that reads the
/// output closes it, as `head` does, there is nothing to say: the tool ends
/// at once with no message.
pub fn write_error(error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::BrokenPipe {
        std::process::exit(0);
    }
    format!("Cannot write the output: {}.", error.kind())
}

/// The folder of the tool and the folder of the logs.
fn paths() -> Result<(PathBuf, PathBuf), String> {
    let home = paths::tool_home().map_err(|e| e.to_string())?;
    let root = paths::log_root().map_err(|e| e.to_string())?;
    Ok((home, root))
}

/// A Windows console shows colors only once it is asked to. When it cannot,
/// no color is used, so that it never prints the codes.
#[cfg(windows)]
fn console_colors() -> bool {
    use std::os::windows::io::AsRawHandle;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleMode(console: *mut std::ffi::c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(console: *mut std::ffi::c_void, mode: u32) -> i32;
    }
    let console = std::io::stdout().as_raw_handle();
    let mut mode = 0;
    // Safe: the handle is the standard output of this process, and `mode`
    // is a valid place for the answer.
    unsafe {
        GetConsoleMode(console, &mut mode) != 0
            && (mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0
                || SetConsoleMode(console, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0)
    }
}

#[cfg(not(windows))]
fn console_colors() -> bool {
    true
}

/// Color only on a terminal, and never when `NO_COLOR` is set and not
/// empty, as <https://no-color.org> asks.
fn use_color(terminal: bool, no_color: Option<OsString>) -> bool {
    terminal && no_color.is_none_or(|value| value.is_empty())
}

#[derive(Debug, Clone, Copy)]
pub struct Style {
    color: bool,
}

impl Style {
    fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub fn red(self, text: &str) -> String {
        self.paint("1;31", text)
    }

    pub fn green(self, text: &str) -> String {
        self.paint("1;32", text)
    }

    pub fn bold(self, text: &str) -> String {
        self.paint("1", text)
    }

    pub fn yellow(self, text: &str) -> String {
        self.paint("33", text)
    }

    pub fn cyan(self, text: &str) -> String {
        self.paint("36", text)
    }

    pub fn dim(self, text: &str) -> String {
        self.paint("2", text)
    }
}

/// A count with a comma between thousands, like `2,310`.
pub fn number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A count with its noun, like `1 session` or `2,310 sessions`.
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", number(n), if n == 1 { one } else { many })
}

/// The line about the links to log folders that do not open. It never names
/// a link or its target: they hold names of projects.
pub fn unopened_links(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some(
            "1 linked log folder does not open, so its logs are not counted. \
             Is the disk connected?"
                .to_string(),
        ),
        n => Some(format!(
            "{} linked log folders do not open, so their logs are not counted. \
             Is the disk connected?",
            number(n)
        )),
    }
}

/// Tells on the error output what could not be read, as the counts miss it.
pub fn tell_skipped(logs: &logs::Logs) {
    if !logs.warnings.is_empty() {
        eprintln!(
            "Skipped {} log lines or files that could not be read.",
            logs.warnings.len()
        );
    }
    if let Some(line) = unopened_links(logs.stats.unopened_links) {
        eprintln!("{line}");
    }
}

/// Reads the logs, with the names of the subagents only when a rule needs
/// them, as they are in other files.
pub fn read_logs(
    root: &std::path::Path,
    days: u32,
    now: SystemTime,
    rules: &[Rule],
) -> Result<logs::Logs, logs::Error> {
    if rules
        .iter()
        .any(|rule| matches!(rule.check, Check::AgentFiles(_)))
    {
        logs::read_with_agent_types(root, days, now)
    } else {
        logs::read(root, days, now)
    }
}

/// After this time, a user who sees no output thinks that the tool is blocked.
const SLOW_READING: Duration = Duration::from_secs(5);

static TOLD_SLOW: AtomicBool = AtomicBool::new(false);

/// Reads the logs, and tells on the error output of a terminal when the
/// reading takes long, as on a slow disk. It tells it once for the program.
pub fn reading<T>(read: impl FnOnce() -> T) -> T {
    let mut err = std::io::stderr();
    let terminal = err.is_terminal() && !TOLD_SLOW.load(Ordering::Relaxed);
    let (value, told) = tell_when_slow(SLOW_READING, terminal, &mut err, read);
    if told {
        TOLD_SLOW.store(true, Ordering::Relaxed);
    }
    value
}

/// Runs `read` and writes one line to `out` when it is not finished after
/// `wait`. It returns as soon as `read` ends, and tells if it wrote the line.
pub fn tell_when_slow<T>(
    wait: Duration,
    terminal: bool,
    out: &mut (dyn Write + Send),
    read: impl FnOnce() -> T,
) -> (T, bool) {
    if !terminal {
        return (read(), false);
    }
    let (done, finished) = mpsc::channel::<()>();
    // The sender moves into the scope, so that a panic in `read` drops it
    // and the waiting thread ends at once.
    std::thread::scope(move |scope| {
        let teller = scope.spawn(move || {
            if finished.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                return false;
            }
            let _ = writeln!(
                out,
                "Reading the logs. This can take some minutes on a slow disk."
            );
            let _ = out.flush();
            true
        });
        let value = read();
        drop(done);
        (value, teller.join().unwrap_or(false))
    })
}

#[cfg(test)]
mod tests;
