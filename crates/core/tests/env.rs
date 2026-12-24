//! Checks the public path functions against the real environment variables.
//!
//! Changing the environment is unsafe when other threads read it, so this
//! file holds a single test and runs in its own process.

use std::env;
use std::path::PathBuf;

use yourowneval_core::paths::{log_root, tool_home, user_rules};

#[test]
fn paths_follow_the_environment_variables() {
    // SAFETY: this is the only test in this binary, so no other thread reads
    // the environment while it changes.
    unsafe {
        env::set_var("HOME", "/home/me");
        env::set_var("USERPROFILE", "/home/me");
        env::remove_var("CLAUDE_CONFIG_DIR");
        env::remove_var("YOUROWNEVAL_HOME");
    }
    assert_eq!(log_root(), Ok(PathBuf::from("/home/me/.claude/projects")));
    assert_eq!(tool_home(), Ok(PathBuf::from("/home/me/.yourowneval")));
    assert_eq!(
        user_rules(),
        Ok(PathBuf::from("/home/me/.claude/CLAUDE.md"))
    );

    unsafe {
        env::set_var("CLAUDE_CONFIG_DIR", "/work/claude");
        env::set_var("YOUROWNEVAL_HOME", "/work/eval");
    }
    assert_eq!(log_root(), Ok(PathBuf::from("/work/claude/projects")));
    assert_eq!(tool_home(), Ok(PathBuf::from("/work/eval")));
}
