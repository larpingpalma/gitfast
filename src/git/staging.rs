use std::path::Path;

use crate::git::client::{GitError, GitExecOptions, run_git, run_git_ok};
use crate::git::status::{FileStatusEntry, FileStatusKind};

/// Stage one or more paths using `git update-index --add --remove --replace -z --stdin`.
pub fn stage_paths(repo_path: &Path, paths: &[&str]) -> Result<(), GitError> {
    if paths.is_empty() {
        return Ok(());
    }

    let mut stdin_bytes = Vec::new();
    for path in paths {
        stdin_bytes.extend_from_slice(path.as_bytes());
        stdin_bytes.push(0);
    }

    run_git(
        repo_path,
        [
            "update-index",
            "--add",
            "--remove",
            "--replace",
            "-z",
            "--stdin",
        ],
        GitExecOptions::with_stdin(&stdin_bytes),
    )?;
    Ok(())
}

/// Stage a single file.
pub fn stage_file(repo_path: &Path, path: &str) -> Result<(), GitError> {
    stage_paths(repo_path, &[path])
}

/// Stage all working-tree changes (modifications, new files, deletions).
pub fn stage_all(repo_path: &Path) -> Result<(), GitError> {
    run_git_ok(repo_path, ["add", "-A"])?;
    Ok(())
}

/// Unstage a single file, handling unborn HEAD cleanly.
pub fn unstage_file(repo_path: &Path, path: &str, is_unborn_head: bool) -> Result<(), GitError> {
    if is_unborn_head {
        run_git(
            repo_path,
            ["rm", "--cached", "--force", "--", path],
            GitExecOptions::with_exit_codes(&[0, 128]),
        )?;
    } else {
        run_git_ok(
            repo_path,
            ["--literal-pathspecs", "reset", "HEAD", "--", path],
        )?;
    }
    Ok(())
}

/// Unstage all staged paths.
pub fn unstage_all(repo_path: &Path, is_unborn_head: bool) -> Result<(), GitError> {
    if is_unborn_head {
        run_git(
            repo_path,
            ["rm", "-r", "--cached", "--force", "--", "."],
            GitExecOptions::with_exit_codes(&[0, 128]),
        )?;
    } else {
        run_git_ok(repo_path, ["reset", "--", "."])?;
    }
    Ok(())
}

/// Discard unstaged working-tree changes for a single file.
pub fn discard_file_changes(repo_path: &Path, file: &FileStatusEntry) -> Result<(), GitError> {
    if file.kind == FileStatusKind::Untracked {
        let full_path = repo_path.join(&file.path);
        if full_path.is_dir() {
            std::fs::remove_dir_all(full_path)?;
        } else if full_path.exists() {
            std::fs::remove_file(full_path)?;
        }
        return Ok(());
    }

    run_git_ok(repo_path, ["checkout", "--", &file.path])?;
    Ok(())
}
