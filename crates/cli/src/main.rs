use std::path::PathBuf;
use std::process::ExitCode;
use std::time::SystemTime;

use clap::{Parser, Subcommand};
use yourowneval_core::check::{RuleResult, check};
use yourowneval_core::rules::Check;
use yourowneval_core::{logs, paths, rules};

mod init;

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
    /// Suggest the rules of your rule files that can be checked.
    Init {
        /// Accept all suggestions without asking.
        #[arg(long)]
        yes: bool,
    },
    /// List the rules to check and the rules that need human judgment.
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
    match cli.command.unwrap_or(Command::Report) {
        Command::Show { rule_id } => match show(&rule_id, cli.logs) {
            Ok(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        },
        Command::Init { yes } => match init::run(yes, cli.logs) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        },
        Command::Rules => match list_rules() {
            Ok(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        },
        Command::Report => {
            eprintln!("not available yet");
            ExitCode::FAILURE
        }
    }
}

/// Reads every log, whatever its age.
const ALL_DAYS: u32 = u32::MAX;

fn list_rules() -> Result<String, String> {
    let home = paths::tool_home().map_err(|e| e.to_string())?;
    let file = match rules::read(&home) {
        Ok(file) => file,
        Err(rules::Error::Missing) => {
            return Err(format!(
                "{}\nRun yourowneval init first.",
                rules::Error::Missing
            ));
        }
        Err(error) => return Err(error.to_string()),
    };
    let mut out = String::new();
    if file.rules.is_empty() {
        out.push_str("Rules to check: none.\n");
    } else {
        out.push_str(&format!("Rules to check ({}):\n", file.rules.len()));
        for rule in &file.rules {
            let kind = match rule.check {
                Check::ForbiddenCommand(_) => "forbidden_command",
                Check::ProtectedFiles(_) => "protected_files",
                Check::CommitMessage(_) => "commit_message",
                Check::ReplyText(_) => "reply_text",
            };
            out.push_str(&format!("  {}  {}  ({kind})\n", rule.id, rule.label));
        }
    }
    if file.judgment.is_empty() {
        out.push_str("\nRules that need human judgment: none.\n");
    } else {
        out.push_str(&format!(
            "\nRules that need human judgment ({}):\n",
            file.judgment.len()
        ));
        for text in &file.judgment {
            let text: Vec<&str> = text.split_whitespace().collect();
            out.push_str(&format!("  {}\n", text.join(" ")));
        }
    }
    Ok(out)
}

fn show(rule_id: &str, logs: Option<PathBuf>) -> Result<String, String> {
    let home = paths::tool_home().map_err(|e| e.to_string())?;
    let rules = rules::read(&home).map_err(|e| e.to_string())?.rules;
    let rule = rules
        .iter()
        .find(|rule| rule.id == rule_id)
        .ok_or_else(|| format!("No rule has the id {rule_id} in rules.toml."))?;
    let root = match logs {
        Some(root) => root,
        None => paths::log_root().map_err(|e| e.to_string())?,
    };
    let logs = logs::read(&root, ALL_DAYS, SystemTime::now()).map_err(|e| e.to_string())?;
    if !logs.warnings.is_empty() {
        eprintln!(
            "Skipped {} log lines or files that could not be read.",
            logs.warnings.len()
        );
    }
    let results = check(std::slice::from_ref(rule), &logs.events);
    Ok(results.first().map(format_result).unwrap_or_default())
}

fn format_result(result: &RuleResult) -> String {
    let rule = result.rule;
    let commits = matches!(rule.check, Check::CommitMessage(_));
    let mut out = format!("{} ({})\n", rule.label, rule.id);
    if rule.text.is_none() {
        out.push_str("This rule is not from a rule file, so it counts in every session.\n");
    }
    if result.groups.is_empty() {
        out.push_str("\nNo check in the logs.\n");
        return out;
    }

    out.push_str(&format!(
        "\n{:<9} {:<24} {:<9} {:>7} {:>7} {:>10} {:>10}{}\n",
        "Week",
        "Model",
        "Agent",
        "Checks",
        "Breaks",
        "Sessions",
        "Broken in",
        if commits { "  Not readable" } else { "" }
    ));
    let (mut checks, mut breaks) = (0, 0);
    let mut versions = std::collections::BTreeSet::new();
    let mut efforts = std::collections::BTreeSet::new();
    for (key, counts) in &result.groups {
        checks += counts.checks;
        breaks += counts.breaks;
        versions.extend(&counts.versions);
        efforts.extend(&counts.efforts);
        let not_readable = if commits {
            format!("  {:>12}", counts.message_not_readable)
        } else {
            String::new()
        };
        out.push_str(&format!(
            "{:<9} {:<24} {:<9} {:>7} {:>7} {:>10} {:>10}{not_readable}\n",
            key.week.to_string(),
            key.model,
            agent(key.subagent),
            counts.checks,
            counts.breaks,
            counts.sessions_checked,
            counts.sessions_broken,
        ));
    }
    out.push_str(&format!("\nChecks: {checks}. Breaks: {breaks}.\n"));
    let list = |set: std::collections::BTreeSet<&String>| {
        let items: Vec<&str> = set.into_iter().map(String::as_str).collect();
        if items.is_empty() {
            "none".to_string()
        } else {
            items.join(", ")
        }
    };
    out.push_str(&format!("Claude Code versions: {}.\n", list(versions)));
    out.push_str(&format!("Effort levels: {}.\n", list(efforts)));

    if !result.breaks.is_empty() {
        out.push_str("\nBreaks:\n");
        for found in &result.breaks {
            out.push_str(&format!(
                "{}  {}  {}  {}  {}\n",
                found.time,
                found.model,
                found.session,
                agent(found.subagent),
                one_line(&found.matched),
            ));
        }
    }
    out
}

fn agent(subagent: bool) -> &'static str {
    if subagent { "subagent" } else { "main" }
}

/// Puts the matched part on one short line.
fn one_line(text: &str) -> String {
    const MAX: usize = 100;
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = flat.chars();
    let short: String = chars.by_ref().take(MAX).collect();
    if chars.next().is_some() {
        format!("{short}...")
    } else {
        short
    }
}
