use std::path::Path;

use crate::git::client::{GitError, GitExecOptions, run_git, run_git_ok};
use crate::git::log::{Commit, get_commit};

/// Options for creating a Git commit.
#[derive(Debug, Clone, Default)]
pub struct CommitOptions {
    pub amend: bool,
    pub no_verify: bool,
    pub sign_off: bool,
    pub allow_empty: bool,
}

/// Format a commit summary and optional body into a standard Git commit message.
pub fn format_commit_message(summary: &str, description: &str) -> Result<String, GitError> {
    let summary = summary.trim();
    if summary.is_empty() {
        return Err(GitError::InvalidArgument(
            "Commit summary cannot be empty".to_string(),
        ));
    }

    let description = description.trim();
    if description.is_empty() {
        Ok(format!("{summary}\n"))
    } else {
        Ok(format!("{summary}\n\n{description}\n"))
    }
}

/// Create a commit from currently staged changes, passing the message via stdin (`-F -`)
/// so user input is never shell-interpolated.
pub fn create_commit(
    repo_path: &Path,
    summary: &str,
    description: &str,
    options: &CommitOptions,
) -> Result<String, GitError> {
    let message = format_commit_message(summary, description)?;

    let mut args = vec!["commit", "-F", "-"];
    if options.amend {
        args.push("--amend");
    }
    if options.no_verify {
        args.push("--no-verify");
    }
    if options.sign_off {
        args.push("--signoff");
    }
    if options.allow_empty {
        args.push("--allow-empty");
    }

    run_git(
        repo_path,
        args,
        GitExecOptions::with_stdin(message.as_bytes()),
    )?;

    let sha_out = run_git_ok(repo_path, ["rev-parse", "HEAD"])?;
    Ok(sha_out.stdout_string().trim().to_string())
}

/// Undo the latest commit while keeping its changes in the working directory
/// and returning the undone commit so its message can be restored in the UI.
pub fn undo_last_commit(repo_path: &Path) -> Result<Commit, GitError> {
    let head_commit = get_commit(repo_path, "HEAD")?.ok_or_else(|| {
        GitError::BadRevision("No commits exist on the current branch to undo".to_string())
    })?;

    if head_commit.parents.is_empty() {
        // Initial commit: delete HEAD ref so branch becomes unborn again while preserving files.
        run_git_ok(repo_path, ["update-ref", "-d", "HEAD"])?;
    } else {
        let first_parent = &head_commit.parents[0];
        run_git_ok(repo_path, ["reset", "--mixed", first_parent])?;
    }

    Ok(head_commit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_commit_message_properly() {
        assert_eq!(format_commit_message("Fix bug", "").unwrap(), "Fix bug\n");
        assert_eq!(
            format_commit_message("  Fix bug  ", "  More details\nline 2  ").unwrap(),
            "Fix bug\n\nMore details\nline 2\n"
        );
        assert!(format_commit_message("   ", "body").is_err());
    }
}
