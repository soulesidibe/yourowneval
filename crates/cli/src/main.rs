use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Shows which rules of your CLAUDE.md were followed in your own Claude Code
/// logs. It sends nothing and reads only the files on this computer.
#[derive(Parser)]
#[command(name = "yourowneval", version)]
struct Cli {
    /// Folder that holds the Claude Code logs.
    #[arg(long, global = true, value_name = "FOLDER")]
    logs: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Show which rules were followed and which were broken. This is the default.
    Report,
    /// Set up yourowneval.
    Init,
    /// List the rules found in your CLAUDE.md.
    Rules,
    /// Show the details of one rule.
    Show {
        /// The rule to show.
        rule_id: String,
    },
}

fn main() -> ExitCode {
    // clap exits with code 2 on wrong arguments and 0 for help and version.
    let cli = Cli::parse();
    // The log folder is read once a command needs the logs.
    let _ = cli.logs;
    match cli.command.unwrap_or(Command::Report) {
        Command::Report | Command::Init | Command::Rules | Command::Show { .. } => {
            eprintln!("not available yet");
            ExitCode::FAILURE
        }
    }
}
