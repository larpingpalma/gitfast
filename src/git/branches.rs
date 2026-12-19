use std::path::Path;

use crate::git::client::{GitError, GitExecOptions, run_git, run_git_ok};

const FIELD_SEP: &str = "\x1f";
const RECORD_SEP: &str = "\x1e";

/// Whether a branch is local (`refs/heads/...`) or remote (`refs/remotes/...`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchType {
    Local,
    Remote,
}

/// Metadata for a local or remote Git branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub name_without_remote: String,
    pub full_ref: String,
    pub upstream: Option<String>,
    pub tip_sha: String,
    pub branch_type: BranchType,
    pub is_head: bool,
}

/// List all local and remote branches, excluding symbolic refs.
pub fn list_branches(repo_path: &Path) -> Result<Vec<Branch>, GitError> {
    let format = format!(
        "--format=%(refname){f}%(refname:short){f}%(upstream:short){f}%(objectname){f}%(symref){f}%(HEAD){r}",
        f = FIELD_SEP,
        r = RECORD_SEP
    );

    let output = run_git(
        repo_path,
        [
            "for-each-ref",
            "--sort=-committerdate",
            &format,
            "refs/heads",
            "refs/remotes",
        ],
        GitExecOptions::with_exit_codes(&[0, 128]),
    )?;

    if output.exit_code == Some(128) {
        return Ok(Vec::new());
    }

    let stdout = output.stdout_string();
    let mut branches = Vec::new();

    for raw_record in stdout.split(RECORD_SEP) {
        let record = raw_record.trim_start_matches(['\n', '\r']);
        if record.is_empty() {
            continue;
        }
        let fields: Vec<&str> = record.split(FIELD_SEP).collect();
        if fields.len() < 6 {
            continue;
        }

        let full_ref = fields[0];
        let short_name = fields[1];
        let upstream_short = fields[2];
        let sha = fields[3];
        let symref = fields[4];
        let head_marker = fields[5];

        // Exclude symbolic refs (e.g., origin/HEAD)
        if !symref.is_empty() {
            continue;
        }

        let branch_type = if full_ref.starts_with("refs/heads/") {
            BranchType::Local
        } else {
            BranchType::Remote
        };

        let name_without_remote = match branch_type {
            BranchType::Local => short_name.to_string(),
            BranchType::Remote => short_name
                .split_once('/')
                .map(|(_, rest)| rest.to_string())
                .unwrap_or_else(|| short_name.to_string()),
        };

        branches.push(Branch {
            name: short_name.to_string(),
            name_without_remote,
            full_ref: full_ref.to_string(),
            upstream: if upstream_short.is_empty() {
                None
            } else {
                Some(upstream_short.to_string())
            },
            tip_sha: sha.to_string(),
            branch_type,
            is_head: head_marker == "*",
        });
    }

    Ok(branches)
}

/// Check out a local or remote branch safely using `--end-of-options`.
pub fn checkout_branch(repo_path: &Path, branch: &Branch) -> Result<(), GitError> {
    let mut args = vec!["checkout".to_string()];
    match branch.branch_type {
        BranchType::Local => {
            args.push("--end-of-options".to_string());
            args.push(branch.name.clone());
            args.push("--".to_string());
        }
        BranchType::Remote => {
            args.push("-b".to_string());
            args.push(branch.name_without_remote.clone());
            args.push("--end-of-options".to_string());
            args.push(branch.full_ref.clone());
            args.push("--".to_string());
        }
    }

    run_git_ok(repo_path, &args)?;
    Ok(())
}

/// Create a new branch and optionally check it out.
pub fn create_branch(
    repo_path: &Path,
    name: &str,
    start_point: Option<&str>,
    checkout: bool,
) -> Result<(), GitError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(GitError::InvalidArgument(
            "Branch name cannot be empty".to_string(),
        ));
    }

    if checkout {
        let mut args = vec!["checkout", "-b", trimmed];
        if let Some(sp) = start_point {
            args.push(sp);
        }
        run_git_ok(repo_path, args)?;
    } else {
        let mut args = vec!["branch", "--", trimmed];
        if let Some(sp) = start_point {
            args.push(sp);
        }
        run_git_ok(repo_path, args)?;
    }

    Ok(())
}

/// Delete a local branch.
pub fn delete_local_branch(repo_path: &Path, name: &str, force: bool) -> Result<(), GitError> {
    let flag = if force { "-D" } else { "-d" };
    run_git_ok(repo_path, ["branch", flag, "--", name])?;
    Ok(())
}

/// Rename a local branch, handling case-only renames on case-insensitive filesystems.
pub fn rename_branch(repo_path: &Path, old_name: &str, new_name: &str) -> Result<(), GitError> {
    match run_git_ok(repo_path, ["branch", "-m", "--", old_name, new_name]) {
        Ok(_) => Ok(()),
        Err(GitError::BranchAlreadyExists(_)) if old_name.eq_ignore_ascii_case(new_name) => {
            run_git_ok(repo_path, ["branch", "-M", "--", old_name, new_name])?;
            Ok(())
        }
        Err(err) => Err(err),
    }
}

/// Sanitize a branch name candidate into a valid Git ref name.
pub fn sanitize_branch_name(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.trim().chars() {
        if ch.is_whitespace() {
            out.push('-');
        } else if !matches!(ch, '~' | '^' | ':' | '?' | '*' | '[' | '\\' | '\x7f')
            && !ch.is_control()
        {
            out.push(ch);
        }
    }
    while out.contains("..") {
        out = out.replace("..", "-");
    }
    out.trim_start_matches(['/', '.', '-'])
        .trim_end_matches(['/', '.'])
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_branch_names() {
        assert_eq!(sanitize_branch_name("feat/my branch"), "feat/my-branch");
        assert_eq!(sanitize_branch_name("..bad:name?"), "badname");
    }
}
