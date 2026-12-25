//! Tells if a Bash call runs from the root of the project, for a
//! `root_folder` rule.
//!
//! Each `cd` and `pushd` of the call is read in order, from the folder that
//! the one before it gave. A `cd` into a folder below the root breaks the
//! rule, except into a folder that has its own root or that cannot be
//! known: one with `.git` in it or in a folder between it and the root, or
//! one that does not exist now. The disk is read for these two facts only,
//! once for each folder, and no file is opened.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::rules::RootRule;
use crate::shell;

/// What one call gives.
#[derive(Debug, PartialEq, Eq)]
pub enum Call {
    /// Every command of the call ran at the root.
    Followed,
    /// The first `cd` into a folder below the root, like `cd packages/app`,
    /// with the folder from the root.
    Broken(String),
    NotACheck,
}

/// A folder from the root of a disk. A Windows folder has a drive, and its
/// names are compared without case.
#[derive(Debug, Clone)]
pub struct Folder {
    drive: Option<char>,
    parts: Vec<String>,
}

impl Folder {
    /// Reads a whole path, like `/work/shop` or `C:\work\shop`. When `like`
    /// is a Windows folder, `/c/work/shop` is read as Git Bash writes it.
    pub fn parse(text: &str, like: Option<&Folder>) -> Option<Folder> {
        let bytes = text.as_bytes();
        let (drive, rest) = match bytes {
            [letter, b':', ..] if letter.is_ascii_alphabetic() => {
                if !matches!(bytes.get(2), None | Some(b'/' | b'\\')) {
                    return None;
                }
                (Some(char::from(letter.to_ascii_lowercase())), &text[2..])
            }
            // A network folder, like `\\server\share`, is not known.
            [b'\\', b'\\', ..] | [b'/', b'/', ..] => return None,
            [b'/' | b'\\', ..] if like.is_some_and(|f| f.drive.is_some()) => {
                let rest = &text[1..];
                let end = rest.find(['/', '\\']).unwrap_or(rest.len());
                match rest.as_bytes()[..end] {
                    [letter] if letter.is_ascii_alphabetic() => {
                        (Some(char::from(letter.to_ascii_lowercase())), &rest[end..])
                    }
                    _ => return None,
                }
            }
            [b'/', ..] => (None, text),
            _ => return None,
        };
        let mut folder = Folder {
            drive,
            parts: Vec::new(),
        };
        folder.walk(rest);
        Some(folder)
    }

    /// Goes to a path from this folder, with `.` and `..`, as `cd` does
    /// without links.
    fn walk(&mut self, path: &str) {
        let separators: &[char] = if self.drive.is_some() {
            &['/', '\\']
        } else {
            &['/']
        };
        for part in path.split(separators) {
            match part {
                "" | "." => {}
                ".." => {
                    self.parts.pop();
                }
                name => self.parts.push(name.to_string()),
            }
        }
    }

    fn same_name(&self, a: &str, b: &str) -> bool {
        if self.drive.is_some() {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    }

    /// Whether `other` is this folder or a folder below it.
    fn holds(&self, other: &Folder) -> bool {
        self.drive == other.drive
            && other.parts.len() >= self.parts.len()
            && self
                .parts
                .iter()
                .zip(&other.parts)
                .all(|(a, b)| self.same_name(a, b))
    }

    fn same(&self, other: &Folder) -> bool {
        self.holds(other) && self.parts.len() == other.parts.len()
    }

    fn depth(&self) -> usize {
        self.parts.len()
    }

    fn path(&self) -> PathBuf {
        match self.drive {
            Some(drive) => PathBuf::from(format!(
                "{}:\\{}",
                drive.to_ascii_uppercase(),
                self.parts.join("\\")
            )),
            None => PathBuf::from(format!("/{}", self.parts.join("/"))),
        }
    }
}

/// What the disk tells about each folder, read once.
#[derive(Debug, Default)]
pub struct Disk {
    seen: HashMap<PathBuf, Probe>,
}

#[derive(Debug, Clone, Copy)]
struct Probe {
    exists: bool,
    /// Has a `.git` file or folder: another repository, a submodule or a
    /// worktree.
    git: bool,
}

impl Disk {
    fn probe(&mut self, folder: &Folder) -> Probe {
        let path = folder.path();
        if let Some(probe) = self.seen.get(&path) {
            return *probe;
        }
        let exists = fs::metadata(&path).is_ok_and(|meta| meta.is_dir());
        let probe = Probe {
            exists,
            git: exists && fs::symlink_metadata(path.join(".git")).is_ok(),
        };
        self.seen.insert(path, probe);
        probe
    }

    /// Whether a folder below `root` counts: it exists now, and neither it
    /// nor a folder between it and the root has `.git`.
    fn counts(&mut self, root: &Folder, target: &Folder) -> bool {
        if !self.probe(target).exists {
            return false;
        }
        let mut between = root.clone();
        for part in &target.parts[root.depth()..] {
            between.parts.push(part.clone());
            if self.probe(&between).git {
                return false;
            }
        }
        true
    }
}

/// The root to use for a call: the deepest of `roots` that holds the
/// folder of the shell, or else the one nearest to the root of the disk.
/// `None` when no root can be read.
pub fn pick<'a>(roots: &[&'a str], cwd: Option<&str>) -> Option<&'a str> {
    let read: Vec<(&str, Folder)> = roots
        .iter()
        .filter_map(|root| Some((*root, Folder::parse(root, None)?)))
        .collect();
    let cwd = cwd.and_then(|cwd| Folder::parse(cwd, None));
    read.iter()
        .filter(|(_, folder)| cwd.as_ref().is_some_and(|cwd| folder.holds(cwd)))
        .max_by_key(|(_, folder)| folder.depth())
        .or_else(|| read.iter().min_by_key(|(_, folder)| folder.depth()))
        .map(|(root, _)| *root)
}

/// Reads one Bash call. `cwd` is the folder of the shell before it, and
/// `home` the home folder of this computer, for `cd ~`.
pub fn check_call(
    rule: &RootRule,
    command: &str,
    cwd: Option<&str>,
    root: &str,
    home: Option<&str>,
    disk: &mut Disk,
) -> Call {
    let Some(root) = Folder::parse(root, None) else {
        return Call::NotACheck;
    };
    let home = home.and_then(|home| Folder::parse(home, None));
    let commands = shell::split(command).commands;
    if commands.is_empty() {
        return Call::NotACheck;
    }
    let mut current = cwd.and_then(|cwd| Folder::parse(cwd, None));
    // The folder before each subshell that is open, outermost first.
    let mut saved: Vec<(usize, Option<Folder>)> = Vec::new();
    let mut broken = None;
    let mut all_at_root = true;
    for command in &commands {
        while saved
            .last()
            .is_some_and(|(id, _)| !command.subshells.contains(id))
        {
            if let Some((_, before)) = saved.pop() {
                current = before;
            }
        }
        for id in &command.subshells {
            if !saved.iter().any(|(open, _)| open == id) {
                saved.push((*id, current.clone()));
            }
        }
        let Some(program) = command.words.first() else {
            continue;
        };
        match program.as_str() {
            "cd" | "pushd" => {
                current = target(command, current.as_ref(), &root, home.as_ref());
                match &current {
                    Some(folder) if root.same(folder) => {}
                    Some(folder) if root.holds(folder) => {
                        all_at_root = false;
                        let relative = folder.parts[root.depth()..].join("/");
                        let absolute = folder.path().to_string_lossy().replace('\\', "/");
                        if broken.is_none()
                            && rule.covers(&relative, &absolute)
                            && disk.counts(&root, folder)
                        {
                            broken = Some(format!("{program} {relative}"));
                        }
                    }
                    _ => all_at_root = false,
                }
            }
            "popd" => {
                current = None;
                all_at_root = false;
            }
            // A command that gives a value, like `git rev-parse` in
            // `cd "$(git rev-parse --show-toplevel)"`, does no work there.
            _ if command.in_value => {}
            _ => {
                if !current.as_ref().is_some_and(|folder| root.same(folder)) {
                    all_at_root = false;
                }
            }
        }
    }
    match broken {
        Some(found) => Call::Broken(found),
        None if all_at_root => Call::Followed,
        None => Call::NotACheck,
    }
}

/// The folder that a `cd` or a `pushd` goes to, when it is known.
fn target(
    command: &shell::Command,
    current: Option<&Folder>,
    root: &Folder,
    home: Option<&Folder>,
) -> Option<Folder> {
    let mut at = 1;
    while let Some(word) = command.words.get(at) {
        match word.as_str() {
            "-P" | "-L" | "-e" | "-@" | "-n" => at += 1,
            "--" => {
                at += 1;
                break;
            }
            _ => break,
        }
    }
    // `cd` without a folder goes home, but `pushd` swaps two folders.
    let Some(word) = command.words.get(at) else {
        return home.filter(|_| command.words[0] == "cd").cloned();
    };
    if command.home.get(at).copied().unwrap_or(false) {
        let rest = ["${HOME}", "$HOME", "~"]
            .iter()
            .find_map(|name| word.strip_prefix(name))?;
        // `$HOME.old` is another folder.
        if !(rest.is_empty() || rest.starts_with('/')) {
            return None;
        }
        let mut folder = home?.clone();
        folder.walk(rest);
        return Some(folder);
    }
    // `-` or `+1` goes to a folder of the past.
    if command.expanded.get(at).copied().unwrap_or(true) {
        let toplevel = [
            "$(git rev-parse --show-toplevel)",
            "`git rev-parse --show-toplevel`",
        ];
        return toplevel.contains(&word.as_str()).then(|| root.clone());
    }
    if word.starts_with(['-', '+', '~']) || word.is_empty() {
        return None;
    }
    if word.starts_with('/') || word.as_bytes().get(1) == Some(&b':') {
        return Folder::parse(word, Some(root));
    }
    let mut folder = current?.clone();
    folder.walk(word);
    Some(folder)
}

#[cfg(test)]
mod tests;
