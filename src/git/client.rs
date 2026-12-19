use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use thiserror::Error;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Structured domain errors for Git operations.
#[derive(Debug, Error)]
pub enum GitError {
    #[error("The directory is not a Git repository: {0}")]
    NotAGitRepository(PathBuf),

    #[error("Repository path does not exist or is not a directory: {0}")]
    InvalidPath(PathBuf),

    #[error("Repository has dubious ownership (configure git safe.directory): {0}")]
    UnsafeRepository(String),

    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),

    #[error("Branch already exists: {0}")]
    BranchAlreadyExists(String),

    #[error("Local changes would be overwritten by checkout: {0}")]
    CheckoutConflict(String),

    #[error("Push rejected by remote (pull changes first or check permissions): {0}")]
    PushRejected(String),

    #[error("Merge conflicts occurred: {0}")]
    MergeConflicts(String),

    #[error("Nothing to commit")]
    NothingToCommit,

    #[error("Invalid or unknown revision: {0}")]
    BadRevision(String),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Git command failed (exit code {exit_code:?}): {message}")]
    CommandFailed {
        args: Vec<String>,
        exit_code: Option<i32>,
        message: String,
        stderr: String,
        stdout: String,
    },

    #[error("Failed to execute git: {0}")]
    Io(#[from] std::io::Error),
}

/// Raw output from executing a Git command.
#[derive(Debug, Clone)]
pub struct GitOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: Option<i32>,
}

impl GitOutput {
    pub fn stdout_string(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_string(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// Options for invoking `git`.
#[derive(Debug, Default)]
pub struct GitExecOptions<'a> {
    pub stdin: Option<&'a [u8]>,
    pub success_exit_codes: &'a [i32],
    pub extra_env: &'a [(&'a str, &'a str)],
}

impl<'a> GitExecOptions<'a> {
    pub fn with_stdin(stdin: &'a [u8]) -> Self {
        Self {
            stdin: Some(stdin),
            success_exit_codes: &[0],
            extra_env: &[],
        }
    }

    pub fn with_exit_codes(codes: &'a [i32]) -> Self {
        Self {
            stdin: None,
            success_exit_codes: codes,
            extra_env: &[],
        }
    }
}

/// Classification of a local directory as a Git repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepositoryType {
    Regular {
        top_level: PathBuf,
        git_dir: PathBuf,
    },
    Bare,
    Missing,
    Unsafe {
        path: String,
    },
}

/// Execute `git` safely without shell interpolation.
pub fn run_git<I, S>(
    cwd: &Path,
    args: I,
    options: GitExecOptions<'_>,
) -> Result<GitOutput, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    if !cwd.is_dir() {
        return Err(GitError::InvalidPath(cwd.to_path_buf()));
    }

    let args_vec: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();

    let mut cmd = Command::new("git");
    cmd.args(&args_vec)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if options.stdin.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    for (key, value) in options.extra_env {
        cmd.env(key, value);
    }

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn()?;

    if let Some(input) = options.stdin
        && let Some(mut stdin_pipe) = child.stdin.take()
    {
        stdin_pipe.write_all(input)?;
    }

    let output = child.wait_with_output()?;
    let exit_code = output.status.code();
    let allowed = if options.success_exit_codes.is_empty() {
        &[0][..]
    } else {
        options.success_exit_codes
    };

    let git_output = GitOutput {
        stdout: output.stdout,
        stderr: output.stderr,
        exit_code,
    };

    if let Some(code) = exit_code
        && allowed.contains(&code)
    {
        return Ok(git_output);
    }

    Err(classify_error(cwd, args_vec, git_output))
}

/// Convenience wrapper for commands where only exit code 0 is valid.
pub fn run_git_ok<I, S>(cwd: &Path, args: I) -> Result<GitOutput, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    run_git(cwd, args, GitExecOptions::with_exit_codes(&[0]))
}

/// Classify Git stderr/stdout into structured domain errors.
fn classify_error(cwd: &Path, args: Vec<String>, output: GitOutput) -> GitError {
    let stderr = output.stderr_string();
    let stdout = output.stdout_string();
    let combined_lower = format!("{stderr}\n{stdout}").to_lowercase();

    if combined_lower.contains("not a git repository") {
        return GitError::NotAGitRepository(cwd.to_path_buf());
    }

    if combined_lower.contains("detected dubious ownership in repository at") {
        return GitError::UnsafeRepository(stderr.trim().to_string());
    }

    if combined_lower.contains("authentication failed")
        || combined_lower.contains("could not read username")
        || combined_lower.contains("could not read password")
        || combined_lower.contains("permission denied (publickey")
        || combined_lower.contains("could not read from remote repository")
        || combined_lower.contains("terminal prompts disabled")
    {
        return GitError::AuthenticationFailed(first_meaningful_line(&stderr, &stdout));
    }

    if combined_lower.contains("already exists") && combined_lower.contains("branch") {
        return GitError::BranchAlreadyExists(first_meaningful_line(&stderr, &stdout));
    }

    if combined_lower.contains("would be overwritten by checkout")
        || combined_lower.contains("would be overwritten by merge")
    {
        return GitError::CheckoutConflict(first_meaningful_line(&stderr, &stdout));
    }

    if combined_lower.contains("[rejected]")
        || combined_lower.contains("non-fast-forward")
        || combined_lower.contains("fetch first")
        || combined_lower.contains("failed to push some refs")
    {
        return GitError::PushRejected(first_meaningful_line(&stderr, &stdout));
    }

    if combined_lower.contains("conflict") && combined_lower.contains("merge failed") {
        return GitError::MergeConflicts(first_meaningful_line(&stderr, &stdout));
    }

    if combined_lower.contains("nothing to commit") {
        return GitError::NothingToCommit;
    }

    if combined_lower.contains("bad revision")
        || combined_lower.contains("unknown revision")
        || combined_lower.contains("ambiguous argument")
    {
        return GitError::BadRevision(first_meaningful_line(&stderr, &stdout));
    }

    let message = first_meaningful_line(&stderr, &stdout);
    GitError::CommandFailed {
        args,
        exit_code: output.exit_code,
        message,
        stderr,
        stdout,
    }
}

fn first_meaningful_line(stderr: &str, stdout: &str) -> String {
    let text = if !stderr.trim().is_empty() {
        stderr
    } else {
        stdout
    };
    text.trim().to_string()
}

/// Inspect a directory to determine whether it is a regular, bare, unsafe, or missing repository.
pub fn get_repository_type(path: &Path) -> Result<RepositoryType, GitError> {
    if !path.is_dir() {
        return Ok(RepositoryType::Missing);
    }

    let result = run_git(
        path,
        [
            "rev-parse",
            "--is-bare-repository",
            "--show-cdup",
            "--git-dir",
        ],
        GitExecOptions::with_exit_codes(&[0, 128]),
    )?;

    if result.exit_code == Some(0) {
        let stdout = result.stdout_string();
        let normalized = stdout.replace("\r\n", "\n");
        if normalized.starts_with("true\n") {
            return Ok(RepositoryType::Bare);
        }

        let mut parts = normalized.splitn(3, '\n');
        if let (Some(is_bare), Some(cdup), Some(git_dir_rest)) =
            (parts.next(), parts.next(), parts.next())
        {
            if is_bare == "true" {
                return Ok(RepositoryType::Bare);
            }
            let git_dir_str = git_dir_rest.trim_end_matches('\n');
            let top_level = resolve_relative(path, cdup);
            let git_dir = resolve_relative(path, git_dir_str);
            return Ok(RepositoryType::Regular { top_level, git_dir });
        }
    }

    let stderr = result.stderr_string();
    if stderr.contains("fatal: detected dubious ownership in repository at ") {
        return Ok(RepositoryType::Unsafe {
            path: path.display().to_string(),
        });
    }

    Ok(RepositoryType::Missing)
}

fn resolve_relative(base: &Path, rel: &str) -> PathBuf {
    let joined = if rel.is_empty() {
        base.to_path_buf()
    } else {
        base.join(rel)
    };
    std::fs::canonicalize(&joined).unwrap_or(joined)
}

/// Validate a local directory is a non-bare Git repository and return its canonical root.
pub fn validate_repository(path: &Path) -> Result<PathBuf, GitError> {
    match get_repository_type(path)? {
        RepositoryType::Regular { top_level, .. } => Ok(top_level),
        RepositoryType::Unsafe { path } => Err(GitError::UnsafeRepository(path)),
        RepositoryType::Bare => Err(GitError::InvalidArgument(
            "Bare repositories are not supported for working-tree operations".to_string(),
        )),
        RepositoryType::Missing => Err(GitError::NotAGitRepository(path.to_path_buf())),
    }
}

/// Resolve the repository's `.git` directory path.
pub fn get_git_dir(repo_path: &Path) -> Result<PathBuf, GitError> {
    match get_repository_type(repo_path)? {
        RepositoryType::Regular { git_dir, .. } => Ok(git_dir),
        _ => Err(GitError::NotAGitRepository(repo_path.to_path_buf())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_output(stderr: &str) -> GitOutput {
        GitOutput {
            stdout: Vec::new(),
            stderr: stderr.as_bytes().to_vec(),
            exit_code: Some(128),
        }
    }

    #[test]
    fn classifies_common_git_errors() {
        let cwd = Path::new(".");
        assert!(matches!(
            classify_error(cwd, vec![], fake_output("fatal: not a git repository")),
            GitError::NotAGitRepository(_)
        ));
        assert!(matches!(
            classify_error(
                cwd,
                vec![],
                fake_output("fatal: Authentication failed for 'https://example.com/a/b.git'")
            ),
            GitError::AuthenticationFailed(_)
        ));
        assert!(matches!(
            classify_error(
                cwd,
                vec![],
                fake_output(" ! [rejected] main -> main (non-fast-forward)")
            ),
            GitError::PushRejected(_)
        ));
        assert!(matches!(
            classify_error(
                cwd,
                vec![],
                fake_output("fatal: a branch named 'feat' already exists")
            ),
            GitError::BranchAlreadyExists(_)
        ));
        assert!(matches!(
            classify_error(
                cwd,
                vec![],
                fake_output(
                    "error: Your local changes to the following files would be overwritten by checkout"
                )
            ),
            GitError::CheckoutConflict(_)
        ));
        assert!(matches!(
            classify_error(
                cwd,
                vec![],
                fake_output("fatal: detected dubious ownership in repository at '/repo'")
            ),
            GitError::UnsafeRepository(_)
        ));
    }
}
