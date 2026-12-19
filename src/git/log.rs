use std::path::Path;

use chrono::{DateTime, FixedOffset, Local, TimeZone, Utc};

use crate::git::client::{GitError, GitExecOptions, run_git, run_git_ok};
use crate::git::status::FileStatusKind;

const FIELD_SEP: &str = "\x1f";
const RECORD_SEP: &str = "\x1e";

/// Author or committer identity parsed from Git's `--date=raw` format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitIdentity {
    pub name: String,
    pub email: String,
    pub timestamp_secs: i64,
    pub tz_offset_minutes: i32,
}

impl CommitIdentity {
    /// Parse `"NAME <EMAIL> UNIX_SECONDS (+|-)HHMM"`.
    pub fn parse(identity: &str) -> Result<Self, GitError> {
        let trimmed = identity.trim();
        let open_lt = trimmed.find(" <").ok_or_else(|| {
            GitError::InvalidArgument(format!("Invalid Git identity (missing '<'): {identity}"))
        })?;
        let name = trimmed[..open_lt].to_string();

        let rest_after_lt = &trimmed[open_lt + 2..];
        let close_gt = rest_after_lt.find("> ").ok_or_else(|| {
            GitError::InvalidArgument(format!("Invalid Git identity (missing '>'): {identity}"))
        })?;
        let email = rest_after_lt[..close_gt].to_string();

        let date_part = rest_after_lt[close_gt + 2..].trim();
        let mut date_tokens = date_part.split_whitespace();
        let ts_str = date_tokens.next().ok_or_else(|| {
            GitError::InvalidArgument(format!("Invalid Git identity timestamp: {identity}"))
        })?;
        let tz_str = date_tokens.next().unwrap_or("+0000");

        let timestamp_secs = ts_str.parse::<i64>().map_err(|_| {
            GitError::InvalidArgument(format!("Invalid Git identity epoch seconds: {identity}"))
        })?;

        let tz_offset_minutes = parse_tz_offset(tz_str).unwrap_or(0);

        Ok(Self {
            name,
            email,
            timestamp_secs,
            tz_offset_minutes,
        })
    }

    pub fn format_relative(&self) -> String {
        let now = Utc::now().timestamp();
        let diff = now - self.timestamp_secs;
        if diff < 0 {
            return self.format_date();
        }
        if diff < 60 {
            return "just now".to_string();
        }
        let mins = diff / 60;
        if mins < 60 {
            return if mins == 1 {
                "1 minute ago".to_string()
            } else {
                format!("{mins} minutes ago")
            };
        }
        let hours = mins / 60;
        if hours < 24 {
            return if hours == 1 {
                "1 hour ago".to_string()
            } else {
                format!("{hours} hours ago")
            };
        }
        let days = hours / 24;
        if days < 30 {
            return if days == 1 {
                "yesterday".to_string()
            } else {
                format!("{days} days ago")
            };
        }
        self.format_date()
    }

    pub fn format_date(&self) -> String {
        if let Some(offset) = FixedOffset::east_opt(self.tz_offset_minutes * 60)
            && let Some(dt) = offset.timestamp_opt(self.timestamp_secs, 0).single()
        {
            return dt.format("%Y-%m-%d %H:%M").to_string();
        }
        if let Some(dt) = DateTime::from_timestamp(self.timestamp_secs, 0) {
            let local_dt = dt.with_timezone(&Local);
            return local_dt.format("%Y-%m-%d %H:%M").to_string();
        }
        self.timestamp_secs.to_string()
    }
}

fn parse_tz_offset(tz: &str) -> Option<i32> {
    let (sign, digits) = if let Some(d) = tz.strip_prefix('-') {
        (-1, d)
    } else if let Some(d) = tz.strip_prefix('+') {
        (1, d)
    } else {
        (1, tz)
    };
    if digits.len() != 4 {
        return None;
    }
    let hours: i32 = digits[0..2].parse().ok()?;
    let mins: i32 = digits[2..4].parse().ok()?;
    Some(sign * (hours * 60 + mins))
}

/// A parsed Git commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub short_sha: String,
    pub summary: String,
    pub body: String,
    pub author: CommitIdentity,
    pub committer: CommitIdentity,
    pub parents: Vec<String>,
    pub tags: Vec<String>,
}

/// A file modified in a historical commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedFileChange {
    pub path: String,
    pub old_path: Option<String>,
    pub kind: FileStatusKind,
    pub commit_sha: String,
}

/// Changed files and line statistics for a commit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChangesetData {
    pub files: Vec<CommittedFileChange>,
    pub lines_added: usize,
    pub lines_deleted: usize,
}

/// Retrieve commits for the repository.
pub fn get_commits(
    repo_path: &Path,
    revision_range: Option<&str>,
    limit: Option<usize>,
    skip: Option<usize>,
) -> Result<Vec<Commit>, GitError> {
    let format = format!(
        "--format=%H{f}%h{f}%s{f}%b{f}%an <%ae> %ad{f}%cn <%ce> %cd{f}%P{f}%D{r}",
        f = FIELD_SEP,
        r = RECORD_SEP
    );

    let mut args = vec!["log".to_string(), "--date=raw".to_string()];
    if let Some(lim) = limit {
        args.push(format!("--max-count={lim}"));
    }
    if let Some(sk) = skip {
        args.push(format!("--skip={sk}"));
    }
    args.push(format);
    args.push("--no-show-signature".to_string());
    args.push("--no-color".to_string());

    if let Some(rev) = revision_range {
        args.push("--end-of-options".to_string());
        args.push(rev.to_string());
    }
    args.push("--".to_string());

    let output = run_git(repo_path, &args, GitExecOptions::with_exit_codes(&[0, 128]))?;
    if output.exit_code == Some(128) {
        // Unborn HEAD -> empty commit history
        return Ok(Vec::new());
    }

    let stdout = output.stdout_string();
    let mut commits = Vec::new();

    for raw_record in stdout.split(RECORD_SEP) {
        let record = raw_record.trim_start_matches(['\n', '\r']);
        if record.is_empty() {
            continue;
        }
        let fields: Vec<&str> = record.split(FIELD_SEP).collect();
        if fields.len() < 8 {
            continue;
        }

        let sha = fields[0].to_string();
        let short_sha = fields[1].to_string();
        let summary = fields[2].to_string();
        let body = fields[3].trim_end().to_string();
        let author = CommitIdentity::parse(fields[4])?;
        let committer = CommitIdentity::parse(fields[5])?;
        let parents = if fields[6].trim().is_empty() {
            Vec::new()
        } else {
            fields[6].split_whitespace().map(String::from).collect()
        };
        let tags = fields[7]
            .split(", ")
            .filter_map(|r| r.strip_prefix("tag: ").map(String::from))
            .collect();

        commits.push(Commit {
            sha,
            short_sha,
            summary,
            body,
            author,
            committer,
            parents,
            tags,
        });
    }

    Ok(commits)
}

/// Get a single commit for `rev`.
pub fn get_commit(repo_path: &Path, rev: &str) -> Result<Option<Commit>, GitError> {
    let mut commits = get_commits(repo_path, Some(rev), Some(1), None)?;
    Ok(commits.pop())
}

/// Get changed files and line statistics for a commit.
pub fn get_commit_changed_files(repo_path: &Path, sha: &str) -> Result<ChangesetData, GitError> {
    let output = run_git_ok(
        repo_path,
        [
            "log",
            sha,
            "-C",
            "-M",
            "-m",
            "-1",
            "--no-show-signature",
            "--first-parent",
            "--raw",
            "--format=format:",
            "--numstat",
            "-z",
            "--",
        ],
    )?;

    parse_raw_log_with_numstat(&output.stdout_string(), sha)
}

pub fn parse_raw_log_with_numstat(stdout: &str, sha: &str) -> Result<ChangesetData, GitError> {
    let mut files = Vec::new();
    let mut lines_added = 0usize;
    let mut lines_deleted = 0usize;
    let mut numstat_idx = 0usize;

    let tokens: Vec<&str> = stdout.split('\0').collect();
    let mut i = 0;

    while i + 1 < tokens.len() {
        let token = tokens[i].trim_start_matches(['\n', '\r']);
        if token.is_empty() {
            i += 1;
            continue;
        }

        if let Some(raw_header) = token.strip_prefix(':') {
            let comps: Vec<&str> = raw_header.split_whitespace().collect();
            let status_code = comps.last().copied().unwrap_or("M");

            let is_rename_or_copy = status_code.starts_with('R') || status_code.starts_with('C');
            let (old_path, path) = if is_rename_or_copy {
                let old = tokens.get(i + 1).copied().unwrap_or_default().to_string();
                let new = tokens.get(i + 2).copied().unwrap_or_default().to_string();
                i += 3;
                (Some(old), new)
            } else {
                let path = tokens.get(i + 1).copied().unwrap_or_default().to_string();
                i += 2;
                (None, path)
            };

            let kind = map_commit_file_status(status_code);
            files.push(CommittedFileChange {
                path,
                old_path,
                kind,
                commit_sha: sha.to_string(),
            });
        } else {
            let mut tab_parts = token.split('\t');
            if let (Some(added_s), Some(deleted_s)) = (tab_parts.next(), tab_parts.next()) {
                if added_s != "-"
                    && let Ok(n) = added_s.parse::<usize>()
                {
                    lines_added += n;
                }
                if deleted_s != "-"
                    && let Ok(n) = deleted_s.parse::<usize>()
                {
                    lines_deleted += n;
                }
            }

            let is_copy_or_rename = files.get(numstat_idx).is_some_and(|f| {
                matches!(f.kind, FileStatusKind::Copied | FileStatusKind::Renamed)
            });

            if is_copy_or_rename {
                i += 3;
            } else {
                i += 1;
            }
            numstat_idx += 1;
        }
    }

    Ok(ChangesetData {
        files,
        lines_added,
        lines_deleted,
    })
}

fn map_commit_file_status(status: &str) -> FileStatusKind {
    match status.as_bytes().first().copied() {
        Some(b'A') => FileStatusKind::New,
        Some(b'D') => FileStatusKind::Deleted,
        Some(b'R') => FileStatusKind::Renamed,
        Some(b'C') => FileStatusKind::Copied,
        Some(b'?') => FileStatusKind::Untracked,
        _ => FileStatusKind::Modified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commit_identity_with_timezone() {
        let id = CommitIdentity::parse("Jane Doe <jane@example.com> 1700000000 +0200").unwrap();
        assert_eq!(id.name, "Jane Doe");
        assert_eq!(id.email, "jane@example.com");
        assert_eq!(id.timestamp_secs, 1_700_000_000);
        assert_eq!(id.tz_offset_minutes, 120);

        let neg = CommitIdentity::parse("John <j@example.com> 1700000000 -0530").unwrap();
        assert_eq!(neg.tz_offset_minutes, -330);
    }

    #[test]
    fn parses_raw_log_with_numstat() {
        let input = ":100644 100644 1111111 2222222 M\x00src/lib.rs\x00:000000 100644 0000000 3333333 A\x00src/new.rs\x005\t2\tsrc/lib.rs\x0010\t0\tsrc/new.rs\x00";
        let cs = parse_raw_log_with_numstat(input, "abc1234").unwrap();
        assert_eq!(cs.files.len(), 2);
        assert_eq!(cs.files[0].path, "src/lib.rs");
        assert_eq!(cs.files[0].kind, FileStatusKind::Modified);
        assert_eq!(cs.files[1].path, "src/new.rs");
        assert_eq!(cs.files[1].kind, FileStatusKind::New);
        assert_eq!(cs.lines_added, 15);
        assert_eq!(cs.lines_deleted, 2);
    }
}
