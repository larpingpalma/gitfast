use std::collections::BTreeSet;
use std::path::Path;

use crate::git::client::{GitError, GitExecOptions, run_git, run_git_ok};

/// A configured Git remote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub name: String,
    pub url: String,
}

/// List configured remotes sorted alphabetically, resolving URL rewrites via Git.
pub fn list_remotes(repo_path: &Path) -> Result<Vec<Remote>, GitError> {
    let check = run_git(
        repo_path,
        ["rev-parse", "--git-dir"],
        GitExecOptions::with_exit_codes(&[0, 128]),
    )?;
    if check.exit_code == Some(128) {
        return Ok(Vec::new());
    }

    let config = run_git(
        repo_path,
        ["config", "--null", "--get-regexp", r"^remote\..+\.url$"],
        GitExecOptions::with_exit_codes(&[0, 1]),
    )?;

    let mut names = BTreeSet::new();
    let stdout = config.stdout_string();
    for entry in stdout.split('\0') {
        if entry.is_empty() {
            continue;
        }
        let Some((key, value)) = entry.split_once('\n') else {
            continue;
        };
        if let Some(name) = key
            .strip_prefix("remote.")
            .and_then(|k| k.strip_suffix(".url"))
        {
            if value.is_empty() {
                names.remove(name);
            } else {
                names.insert(name.to_string());
            }
        }
    }

    let mut remotes = Vec::with_capacity(names.len());
    for name in names {
        let url_out = run_git_ok(
            repo_path,
            [
                "-c",
                "transfer.credentialsInUrl=allow",
                "ls-remote",
                "--get-url",
                "--",
                &name,
            ],
        )?;
        let url = url_out
            .stdout_string()
            .trim_end_matches(['\r', '\n'])
            .to_string();
        remotes.push(Remote { name, url });
    }

    Ok(remotes)
}

/// Pick the default remote (`origin` if present, otherwise first alphabetically).
pub fn default_remote(remotes: &[Remote]) -> Option<&Remote> {
    remotes
        .iter()
        .find(|r| r.name == "origin")
        .or_else(|| remotes.first())
}

/// Fetch from a remote with `--prune --recurse-submodules=on-demand`.
pub fn fetch(repo_path: &Path, remote_name: &str) -> Result<(), GitError> {
    run_git_ok(
        repo_path,
        [
            "fetch",
            "--prune",
            "--recurse-submodules=on-demand",
            "--",
            remote_name,
        ],
    )?;
    Ok(())
}

/// Pull from a remote.
pub fn pull(repo_path: &Path, remote_name: &str) -> Result<(), GitError> {
    // `git pull` forwards the remote name to child `git fetch` without `--`.
    if remote_name.starts_with('-') {
        return Err(GitError::InvalidArgument(
            "Cannot pull from a remote whose name starts with '-'".to_string(),
        ));
    }

    run_git_ok(
        repo_path,
        ["pull", "--ff", "--recurse-submodules", "--", remote_name],
    )?;
    Ok(())
}

/// Push the local branch to the remote, automatically setting upstream if not configured.
pub fn push(
    repo_path: &Path,
    remote_name: &str,
    local_branch: &str,
    has_upstream: bool,
    force_with_lease: bool,
) -> Result<(), GitError> {
    let mut args = vec!["push"];
    if !has_upstream {
        args.push("--set-upstream");
    } else if force_with_lease {
        args.push("--force-with-lease");
    }
    args.push("--");
    args.push(remote_name);
    args.push(local_branch);

    run_git_ok(repo_path, args)?;
    Ok(())
}

/// Configure upstream tracking branch for a local branch.
pub fn set_upstream(
    repo_path: &Path,
    local_branch: &str,
    upstream_ref: &str,
) -> Result<(), GitError> {
    let flag = format!("--set-upstream-to={upstream_ref}");
    run_git_ok(repo_path, ["branch", &flag, "--", local_branch])?;
    Ok(())
}

/// Add a remote to the repository.
pub fn add_remote(repo_path: &Path, name: &str, url: &str) -> Result<Remote, GitError> {
    run_git_ok(repo_path, ["remote", "add", "--", name, url])?;
    Ok(Remote {
        name: name.to_string(),
        url: url.to_string(),
    })
}

/// Clone a repository into `target_dir`.
pub fn clone_repository(url: &str, target_dir: &Path) -> Result<(), GitError> {
    let trimmed_url = url.trim();
    if trimmed_url.is_empty() {
        return Err(GitError::InvalidArgument(
            "Repository URL cannot be empty".to_string(),
        ));
    }
    // Reject unsafe `ext::` transport protocol.
    if trimmed_url.to_ascii_lowercase().starts_with("ext::") {
        return Err(GitError::InvalidArgument(
            "The 'ext::' Git transport protocol is not supported".to_string(),
        ));
    }

    let parent = target_dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| GitError::InvalidPath(target_dir.to_path_buf()))?;

    if !parent.exists() {
        std::fs::create_dir_all(parent)?;
    }

    let target_str = target_dir.to_string_lossy().into_owned();
    run_git_ok(
        parent,
        [
            "clone",
            "--recurse-submodules",
            "--",
            trimmed_url,
            &target_str,
        ],
    )?;
    Ok(())
}

/// Initialize a new Git repository at `path`.
pub fn init_repository(path: &Path, initial_branch: Option<&str>) -> Result<(), GitError> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }

    let mut args = vec!["init"];
    if let Some(branch) = initial_branch
        && !branch.trim().is_empty()
    {
        args.push("-b");
        args.push(branch.trim());
    }

    run_git_ok(path, args)?;
    Ok(())
}
