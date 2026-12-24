use super::*;

fn home() -> Option<PathBuf> {
    Some(PathBuf::from("/home/me"))
}

#[test]
fn log_root_uses_claude_config_dir_when_set() {
    let root = log_root_from(Some("/work/claude".into()), home());
    assert_eq!(root, Ok(PathBuf::from("/work/claude/projects")));
}

#[test]
fn log_root_defaults_to_claude_folder_in_home() {
    let root = log_root_from(None, home());
    assert_eq!(root, Ok(PathBuf::from("/home/me/.claude/projects")));
}

#[test]
fn log_root_ignores_empty_claude_config_dir() {
    let root = log_root_from(Some("".into()), home());
    assert_eq!(root, Ok(PathBuf::from("/home/me/.claude/projects")));
}

#[test]
fn log_root_with_claude_config_dir_needs_no_home() {
    let root = log_root_from(Some("/work/claude".into()), None);
    assert_eq!(root, Ok(PathBuf::from("/work/claude/projects")));
}

#[test]
fn log_root_fails_without_variable_and_home() {
    assert_eq!(log_root_from(None, None), Err(Error::NoHome));
}

#[test]
fn tool_home_uses_yourowneval_home_when_set() {
    let dir = tool_home_from(Some("/work/eval".into()), home());
    assert_eq!(dir, Ok(PathBuf::from("/work/eval")));
}

#[test]
fn tool_home_defaults_to_folder_in_home() {
    let dir = tool_home_from(None, home());
    assert_eq!(dir, Ok(PathBuf::from("/home/me/.yourowneval")));
}

#[test]
fn tool_home_ignores_empty_yourowneval_home() {
    let dir = tool_home_from(Some("".into()), home());
    assert_eq!(dir, Ok(PathBuf::from("/home/me/.yourowneval")));
}

#[test]
fn tool_home_fails_without_variable_and_home() {
    assert_eq!(tool_home_from(None, None), Err(Error::NoHome));
}

#[test]
fn user_rules_are_in_the_claude_folder() {
    let file = user_rules_from(None, home());
    assert_eq!(file, Ok(PathBuf::from("/home/me/.claude/CLAUDE.md")));
    let file = user_rules_from(Some("/work/claude".into()), None);
    assert_eq!(file, Ok(PathBuf::from("/work/claude/CLAUDE.md")));
}
