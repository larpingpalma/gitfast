use std::collections::BTreeMap;
use std::path::Path;

use crate::git::client::{GitError, GitExecOptions, get_git_dir, run_git};

/// Ahead/behind commit counts compared to the upstream tracking branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AheadBehind {
    pub ahead: usize,
    pub behind: usize,
}

/// Raw Git index or working-tree status character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitStatusChar {
    Unchanged,
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    UpdatedButUnmerged,
    Untracked,
}

impl GitStatusChar {
    pub fn from_byte(b: u8) -> Self {
        match b {
            b'.' | b' ' => Self::Unchanged,
            b'M' => Self::Modified,
            b'A' => Self::Added,
            b'D' => Self::Deleted,
            b'R' => Self::Renamed,
            b'C' => Self::Copied,
            b'T' => Self::TypeChanged,
            b'U' => Self::UpdatedButUnmerged,
            b'?' => Self::Untracked,
            _ => Self::Modified,
        }
    }

    pub fn is_changed(self) -> bool {
        self != Self::Unchanged
    }
}

/// Submodule status parsed from porcelain v2 `S[C.][M.][U.]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubmoduleStatus {
    pub commit_changed: bool,
    pub modified_changes: bool,
    pub untracked_changes: bool,
}

/// High-level file status kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatusKind {
    New,
    Modified,
    Deleted,
    Copied,
    Renamed,
    Conflicted,
    Untracked,
}

impl FileStatusKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::New => "Added",
            Self::Modified => "Modified",
            Self::Deleted => "Deleted",
            Self::Copied => "Copied",
            Self::Renamed => "Renamed",
            Self::Conflicted => "Conflicted",
            Self::Untracked => "Untracked",
        }
    }
}

/// A single changed file entry in the working tree and/or index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStatusEntry {
    pub path: String,
    pub old_path: Option<String>,
    pub kind: FileStatusKind,
    pub index_status: GitStatusChar,
    pub working_tree_status: GitStatusChar,
    pub rename_score: Option<u8>,
    pub submodule: Option<SubmoduleStatus>,
    pub status_code: String,
}

impl FileStatusEntry {
    /// Whether this file has staged changes in the Git index.
    pub fn is_staged(&self) -> bool {
        self.index_status.is_changed()
            && self.index_status != GitStatusChar::Untracked
            && self.kind != FileStatusKind::Conflicted
    }

    /// Whether this file has unstaged changes in the working tree (or is untracked).
    pub fn is_unstaged(&self) -> bool {
        self.working_tree_status.is_changed()
            || self.kind == FileStatusKind::Untracked
            || self.kind == FileStatusKind::Conflicted
    }

    /// Status kind specifically for the staged view.
    pub fn staged_kind(&self) -> FileStatusKind {
        match self.index_status {
            GitStatusChar::Added => FileStatusKind::New,
            GitStatusChar::Deleted => FileStatusKind::Deleted,
            GitStatusChar::Renamed => FileStatusKind::Renamed,
            GitStatusChar::Copied => FileStatusKind::Copied,
            _ => FileStatusKind::Modified,
        }
    }

    /// Status kind specifically for the unstaged view.
    pub fn unstaged_kind(&self) -> FileStatusKind {
        if self.kind == FileStatusKind::Conflicted {
            return FileStatusKind::Conflicted;
        }
        match self.working_tree_status {
            GitStatusChar::Untracked => FileStatusKind::Untracked,
            GitStatusChar::Added => FileStatusKind::New,
            GitStatusChar::Deleted => FileStatusKind::Deleted,
            GitStatusChar::Renamed => FileStatusKind::Renamed,
            GitStatusChar::Copied => FileStatusKind::Copied,
            _ => FileStatusKind::Modified,
        }
    }
}

/// Complete repository working-tree status.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusResult {
    pub current_branch: Option<String>,
    pub current_upstream: Option<String>,
    pub current_tip: Option<String>,
    pub is_detached_head: bool,
    pub is_unborn_head: bool,
    pub ahead_behind: Option<AheadBehind>,
    pub files: Vec<FileStatusEntry>,
    pub merge_head_found: bool,
    pub rebase_in_progress: bool,
    pub cherry_pick_in_progress: bool,
    pub has_conflicts: bool,
}

impl StatusResult {
    pub fn staged_files(&self) -> Vec<&FileStatusEntry> {
        self.files.iter().filter(|f| f.is_staged()).collect()
    }

    pub fn unstaged_files(&self) -> Vec<&FileStatusEntry> {
        self.files.iter().filter(|f| f.is_unstaged()).collect()
    }
}

/// Run `git status --no-optional-locks --untracked-files=all --branch --porcelain=2 -z`
/// and parse the result.
pub fn get_status(repo_path: &Path) -> Result<StatusResult, GitError> {
    let output = run_git(
        repo_path,
        [
            "--no-optional-locks",
            "status",
            "--untracked-files=all",
            "--branch",
            "--porcelain=2",
            "-z",
        ],
        GitExecOptions::with_exit_codes(&[0, 128]),
    )?;

    if output.exit_code == Some(128) {
        return Err(GitError::NotAGitRepository(repo_path.to_path_buf()));
    }

    let mut result = parse_porcelain_v2_z(&output.stdout)?;

    if let Ok(git_dir) = get_git_dir(repo_path) {
        result.merge_head_found = git_dir.join("MERGE_HEAD").exists();
        result.cherry_pick_in_progress = git_dir.join("CHERRY_PICK_HEAD").exists();
        result.rebase_in_progress =
            git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists();
    }

    Ok(result)
}

/// Parse raw NUL-delimited output of `git status --porcelain=2 --branch -z`.
pub fn parse_porcelain_v2_z(raw: &[u8]) -> Result<StatusResult, GitError> {
    let tokens: Vec<&[u8]> = raw.split(|&b| b == 0).collect();
    let mut result = StatusResult::default();
    let mut files_map: BTreeMap<String, FileStatusEntry> = BTreeMap::new();

    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i];
        i += 1;

        if token.is_empty() {
            continue;
        }

        let field = String::from_utf8_lossy(token);

        if let Some(header) = field.strip_prefix("# ") {
            parse_header(&mut result, header);
            continue;
        }

        let first = token[0];
        match first {
            b'1' => {
                if let Some(entry) = parse_changed_entry(&field) {
                    insert_status_entry(&mut files_map, entry);
                }
            }
            b'2' => {
                let old_path = tokens
                    .get(i)
                    .map(|b| String::from_utf8_lossy(b).into_owned());
                i += 1;
                if let Some(entry) = parse_renamed_or_copied_entry(&field, old_path) {
                    insert_status_entry(&mut files_map, entry);
                }
            }
            b'u' => {
                if let Some(entry) = parse_unmerged_entry(&field) {
                    result.has_conflicts = true;
                    insert_status_entry(&mut files_map, entry);
                }
            }
            b'?' => {
                if let Some(path) = field.strip_prefix("? ") {
                    let entry = FileStatusEntry {
                        path: path.to_string(),
                        old_path: None,
                        kind: FileStatusKind::Untracked,
                        index_status: GitStatusChar::Untracked,
                        working_tree_status: GitStatusChar::Untracked,
                        rename_score: None,
                        submodule: None,
                        status_code: "??".to_string(),
                    };
                    // If a delete was staged and an untracked file exists
                    // at the same path, keep a single entry.
                    files_map.insert(entry.path.clone(), entry);
                }
            }
            b'!' => {
                // Ignored entry
            }
            _ => {}
        }
    }

    result.files = files_map.into_values().collect();
    Ok(result)
}

fn insert_status_entry(map: &mut BTreeMap<String, FileStatusEntry>, entry: FileStatusEntry) {
    // When a file is added in the index and deleted in the working tree (AD),
    // it won't be part of the commit, so skip displaying it.
    if entry.index_status == GitStatusChar::Added
        && entry.working_tree_status == GitStatusChar::Deleted
    {
        return;
    }
    map.insert(entry.path.clone(), entry);
}

fn parse_header(result: &mut StatusResult, header: &str) {
    if let Some(oid) = header.strip_prefix("branch.oid ") {
        if oid == "(initial)" {
            result.is_unborn_head = true;
            result.current_tip = None;
        } else if !oid.is_empty() && oid.chars().all(|c| c.is_ascii_hexdigit()) {
            result.is_unborn_head = false;
            result.current_tip = Some(oid.to_string());
        }
    } else if let Some(head) = header.strip_prefix("branch.head ") {
        if head == "(detached)" {
            result.is_detached_head = true;
            result.current_branch = None;
        } else {
            result.is_detached_head = false;
            result.current_branch = Some(head.to_string());
        }
    } else if let Some(upstream) = header.strip_prefix("branch.upstream ") {
        result.current_upstream = Some(upstream.to_string());
    } else if let Some(ab) = header.strip_prefix("branch.ab ") {
        let mut parts = ab.split_whitespace();
        if let (Some(ahead_str), Some(behind_str)) = (parts.next(), parts.next())
            && let (Some(a), Some(b)) = (
                ahead_str.strip_prefix('+').and_then(|s| s.parse().ok()),
                behind_str.strip_prefix('-').and_then(|s| s.parse().ok()),
            )
        {
            result.ahead_behind = Some(AheadBehind {
                ahead: a,
                behind: b,
            });
        }
    }
}

fn parse_submodule_status(code: &str) -> Option<SubmoduleStatus> {
    let bytes = code.as_bytes();
    if bytes.len() == 4 && bytes[0] == b'S' {
        Some(SubmoduleStatus {
            commit_changed: bytes[1] == b'C',
            modified_changes: bytes[2] == b'M',
            untracked_changes: bytes[3] == b'U',
        })
    } else {
        None
    }
}

/// Parse `1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>`.
fn parse_changed_entry(field: &str) -> Option<FileStatusEntry> {
    let mut parts = field.splitn(9, ' ');
    let _kind = parts.next()?; // "1"
    let xy = parts.next()?;
    let sub = parts.next()?;
    let _mh = parts.next()?;
    let _mi = parts.next()?;
    let _mw = parts.next()?;
    let _hh = parts.next()?;
    let _hi = parts.next()?;
    let path = parts.next()?;

    let xy_bytes = xy.as_bytes();
    if xy_bytes.len() != 2 {
        return None;
    }

    let index_status = GitStatusChar::from_byte(xy_bytes[0]);
    let working_tree_status = GitStatusChar::from_byte(xy_bytes[1]);

    let kind = match xy {
        "A." | ".A" | "AM" | "AD" => FileStatusKind::New,
        "D." | ".D" => FileStatusKind::Deleted,
        _ => FileStatusKind::Modified,
    };

    Some(FileStatusEntry {
        path: path.to_string(),
        old_path: None,
        kind,
        index_status,
        working_tree_status,
        rename_score: None,
        submodule: parse_submodule_status(sub),
        status_code: xy.to_string(),
    })
}

/// Parse `2 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <X><score> <path>`.
fn parse_renamed_or_copied_entry(field: &str, old_path: Option<String>) -> Option<FileStatusEntry> {
    let mut parts = field.splitn(10, ' ');
    let _kind = parts.next()?; // "2"
    let xy = parts.next()?;
    let sub = parts.next()?;
    let _mh = parts.next()?;
    let _mi = parts.next()?;
    let _mw = parts.next()?;
    let _hh = parts.next()?;
    let _hi = parts.next()?;
    let score_field = parts.next()?;
    let path = parts.next()?;

    let xy_bytes = xy.as_bytes();
    if xy_bytes.len() != 2 {
        return None;
    }

    let index_status = GitStatusChar::from_byte(xy_bytes[0]);
    let working_tree_status = GitStatusChar::from_byte(xy_bytes[1]);
    let score = score_field.get(1..).and_then(|s| s.parse::<u8>().ok());
    let kind = if score_field.starts_with('C') {
        FileStatusKind::Copied
    } else {
        FileStatusKind::Renamed
    };

    Some(FileStatusEntry {
        path: path.to_string(),
        old_path,
        kind,
        index_status,
        working_tree_status,
        rename_score: score,
        submodule: parse_submodule_status(sub),
        status_code: xy.to_string(),
    })
}

/// Parse `u <xy> <sub> <m1> <m2> <m3> <mW> <h1> <h2> <h3> <path>`.
fn parse_unmerged_entry(field: &str) -> Option<FileStatusEntry> {
    let mut parts = field.splitn(11, ' ');
    let _kind = parts.next()?; // "u"
    let xy = parts.next()?;
    let sub = parts.next()?;
    for _ in 0..7 {
        parts.next()?;
    }
    let path = parts.next()?;

    let xy_bytes = xy.as_bytes();
    if xy_bytes.len() != 2 {
        return None;
    }

    Some(FileStatusEntry {
        path: path.to_string(),
        old_path: None,
        kind: FileStatusKind::Conflicted,
        index_status: GitStatusChar::from_byte(xy_bytes[0]),
        working_tree_status: GitStatusChar::from_byte(xy_bytes[1]),
        rename_score: None,
        submodule: parse_submodule_status(sub),
        status_code: xy.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_v2_headers_and_entries() {
        let mut raw = Vec::new();
        for item in [
            "# branch.oid 0123456789abcdef0123456789abcdef01234567",
            "# branch.head main",
            "# branch.upstream origin/main",
            "# branch.ab +3 -2",
            "1 .M N... 100644 100644 100644 aaaaaaa bbbbbbb src/main.rs",
            "1 A. N... 000000 100644 100644 0000000 ccccccc src/new.rs",
            "2 R. N... 100644 100644 100644 ddddddd eeeeeee R100 src/renamed.rs",
            "src/old_name.rs",
            "? untracked file with spaces.txt",
        ] {
            raw.extend_from_slice(item.as_bytes());
            raw.push(0);
        }

        let status = parse_porcelain_v2_z(&raw).expect("should parse porcelain v2");
        assert_eq!(status.current_branch.as_deref(), Some("main"));
        assert_eq!(status.current_upstream.as_deref(), Some("origin/main"));
        assert_eq!(
            status.ahead_behind,
            Some(AheadBehind {
                ahead: 3,
                behind: 2
            })
        );
        assert!(!status.is_detached_head);
        assert_eq!(status.files.len(), 4);

        let renamed = status
            .files
            .iter()
            .find(|f| f.path == "src/renamed.rs")
            .unwrap();
        assert_eq!(renamed.kind, FileStatusKind::Renamed);
        assert_eq!(renamed.old_path.as_deref(), Some("src/old_name.rs"));
        assert_eq!(renamed.rename_score, Some(100));
        assert!(renamed.is_staged());

        let untracked = status
            .files
            .iter()
            .find(|f| f.path == "untracked file with spaces.txt")
            .unwrap();
        assert_eq!(untracked.kind, FileStatusKind::Untracked);
        assert!(untracked.is_unstaged());
        assert!(!untracked.is_staged());
    }

    #[test]
    fn parses_detached_and_unborn_head() {
        let mut raw = Vec::new();
        for item in ["# branch.oid (initial)", "# branch.head main"] {
            raw.extend_from_slice(item.as_bytes());
            raw.push(0);
        }
        let unborn = parse_porcelain_v2_z(&raw).unwrap();
        assert!(unborn.is_unborn_head);
        assert_eq!(unborn.current_tip, None);
        assert_eq!(unborn.current_branch.as_deref(), Some("main"));

        let mut detached_raw = Vec::new();
        for item in [
            "# branch.oid deadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
            "# branch.head (detached)",
        ] {
            detached_raw.extend_from_slice(item.as_bytes());
            detached_raw.push(0);
        }
        let detached = parse_porcelain_v2_z(&detached_raw).unwrap();
        assert!(detached.is_detached_head);
        assert_eq!(detached.current_branch, None);
    }

    #[test]
    fn skips_added_then_deleted_entries() {
        let raw = b"1 AD N... 000000 100644 000000 0000000 aaaaaaa gone.txt\0";
        let status = parse_porcelain_v2_z(raw).unwrap();
        assert!(status.files.is_empty());
    }
}
