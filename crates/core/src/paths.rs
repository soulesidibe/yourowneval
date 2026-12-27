//! Where the tool keeps its files and where it finds the logs.
//!
//! These functions only compute paths. They never create a folder, so that
//! a command which writes nothing leaves no trace on the disk.

use std::env;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

/// The folder of the tool: `$YOUROWNEVAL_HOME`, or `~/.yourowneval`.
pub fn tool_home() -> Result<PathBuf, Error> {
    tool_home_from(env::var_os("YOUROWNEVAL_HOME"), env::home_dir())
}

/// The folder of the tool as the user knows it: the value of
/// `YOUROWNEVAL_HOME` when it is set, or `~/.yourowneval`.
pub fn tool_home_name() -> String {
    match non_empty(env::var_os("YOUROWNEVAL_HOME")) {
        Some(dir) => dir.to_string_lossy().into_owned(),
        None => "~/.yourowneval".to_string(),
    }
}

/// `~/.yourowneval`, when `YOUROWNEVAL_HOME` does not name a folder. Only
/// this folder of the tool gets its rights fixed: a folder that the user
/// named keeps the rights that the user chose.
pub fn default_tool_home() -> Option<PathBuf> {
    match non_empty(env::var_os("YOUROWNEVAL_HOME")) {
        Some(_) => None,
        None => tool_home_from(None, env::home_dir()).ok(),
    }
}

/// The root of the Claude Code logs: `$CLAUDE_CONFIG_DIR/projects`, or
/// `~/.claude/projects`.
pub fn log_root() -> Result<PathBuf, Error> {
    log_root_from(env::var_os("CLAUDE_CONFIG_DIR"), env::home_dir())
}

/// The rule file of the user: `$CLAUDE_CONFIG_DIR/CLAUDE.md`, or
/// `~/.claude/CLAUDE.md`.
pub fn user_rules() -> Result<PathBuf, Error> {
    user_rules_from(env::var_os("CLAUDE_CONFIG_DIR"), env::home_dir())
}

/// The home folder of this computer, for a `cd ~` in the logs. `None` when
/// it is not known or is not valid text.
pub fn home_folder() -> Option<String> {
    env::home_dir()?.into_os_string().into_string().ok()
}

/// Same as [`tool_home`], with the variable and the home folder given, so
/// tests do not have to change the environment of the process.
fn tool_home_from(var: Option<OsString>, home: Option<PathBuf>) -> Result<PathBuf, Error> {
    match non_empty(var) {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => Ok(home.ok_or(Error::NoHome)?.join(".yourowneval")),
    }
}

/// Same as [`log_root`], with the variable and the home folder given.
fn log_root_from(var: Option<OsString>, home: Option<PathBuf>) -> Result<PathBuf, Error> {
    Ok(claude_dir_from(var, home)?.join("projects"))
}

/// Same as [`user_rules`], with the variable and the home folder given.
fn user_rules_from(var: Option<OsString>, home: Option<PathBuf>) -> Result<PathBuf, Error> {
    Ok(claude_dir_from(var, home)?.join("CLAUDE.md"))
}

fn claude_dir_from(var: Option<OsString>, home: Option<PathBuf>) -> Result<PathBuf, Error> {
    match non_empty(var) {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => Ok(home.ok_or(Error::NoHome)?.join(".claude")),
    }
}

// A variable set to an empty string is a common way to unset it in a shell.
fn non_empty(var: Option<OsString>) -> Option<OsString> {
    var.filter(|value| !value.is_empty())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    NoHome,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoHome => write!(f, "Cannot find your home folder."),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests;
