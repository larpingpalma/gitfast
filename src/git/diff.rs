use std::path::Path;

use crate::git::client::{GitError, GitExecOptions, run_git};
use crate::git::status::{FileStatusEntry, FileStatusKind};

/// Empty Git tree SHA used for diffing against an unborn HEAD.
pub const NULL_TREE_SHA: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// Hard upper bound for diff buffers (70 MB).
pub const MAX_DIFF_BUFFER_SIZE: usize = 70_000_000;

/// Soft threshold above which a diff is flagged as large (~4.375 MB).
pub const MAX_REASONABLE_DIFF_SIZE: usize = MAX_DIFF_BUFFER_SIZE / 16;

/// Longest single line before flagging as a large diff.
pub const MAX_CHARACTERS_PER_LINE: usize = 5_000;

/// Type of a line inside a parsed unified diff hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineType {
    Hunk,
    Context,
    Add,
    Delete,
}

/// A single line in a parsed unified diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub text: String,
    pub line_type: DiffLineType,
    pub old_line_number: Option<usize>,
    pub new_line_number: Option<usize>,
    pub no_trailing_newline: bool,
}

/// Parsed `@@ -old_start,old_count +new_start,new_count @@` hunk header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunkHeader {
    pub old_start_line: usize,
    pub old_line_count: usize,
    pub new_start_line: usize,
    pub new_line_count: usize,
    pub heading: String,
}

/// A unified diff hunk containing its header line and diff lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub header: DiffHunkHeader,
    pub lines: Vec<DiffLine>,
}

/// Parsed textual unified diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDiff {
    pub header: String,
    pub hunks: Vec<DiffHunk>,
    pub is_binary: bool,
    pub max_line_number: usize,
    pub additions: usize,
    pub deletions: usize,
    pub has_hidden_bidi_chars: bool,
    pub file_mode_change: Option<String>,
}

/// High-level diff representation for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDiff {
    Text(ParsedDiff),
    Binary {
        file_size: Option<u64>,
    },
    LargeText {
        byte_size: usize,
        parsed: Option<ParsedDiff>,
    },
    Empty {
        note: String,
    },
    Unrenderable {
        reason: String,
    },
}

/// Which side of working-tree changes to diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffScope {
    Unstaged,
    Staged,
}

/// Check for invisible Unicode bidirectional control characters.
pub fn has_hidden_bidi_chars(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
}

/// Parse a unified diff produced by `git diff` or `git log --patch`.
pub fn parse_unified_diff(text: &str) -> Result<ParsedDiff, GitError> {
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let mut idx = 0;
    let mut header_lines = Vec::new();
    let mut is_binary = false;
    let mut found_plus_header = false;
    let mut file_mode_change = None;

    // 1. Parse diff header up to `+++` or binary marker
    while idx < lines.len() {
        let line = lines[idx];
        idx += 1;

        if line.starts_with("old mode ") || line.starts_with("new mode ") {
            file_mode_change = Some(line.to_string());
        }

        if (line.starts_with("Binary files ") && line.ends_with("differ"))
            || line == "GIT binary patch"
        {
            is_binary = true;
            header_lines.push(line);
            break;
        }

        header_lines.push(line);

        if line.starts_with("+++ ") {
            found_plus_header = true;
            break;
        }
    }

    let header = header_lines.join("\n");

    if is_binary {
        return Ok(ParsedDiff {
            header,
            hunks: Vec::new(),
            is_binary: true,
            max_line_number: 0,
            additions: 0,
            deletions: 0,
            has_hidden_bidi_chars: false,
            file_mode_change,
        });
    }

    if !found_plus_header {
        return Ok(ParsedDiff {
            header,
            hunks: Vec::new(),
            is_binary: false,
            max_line_number: 0,
            additions: 0,
            deletions: 0,
            has_hidden_bidi_chars: false,
            file_mode_change,
        });
    }

    // 2. Parse hunks
    let mut hunks = Vec::new();
    let mut max_line_number = 0usize;
    let mut additions = 0usize;
    let mut deletions = 0usize;

    while idx < lines.len() {
        let line = lines[idx];
        if line.is_empty() {
            idx += 1;
            continue;
        }
        if !line.starts_with("@@ ") {
            // Stop or skip metadata lines if multiple headers appear
            idx += 1;
            continue;
        }

        let hunk_header = parse_hunk_header(line)?;
        idx += 1;

        let mut hunk_lines = Vec::new();
        hunk_lines.push(DiffLine {
            text: line.to_string(),
            line_type: DiffLineType::Hunk,
            old_line_number: None,
            new_line_number: None,
            no_trailing_newline: false,
        });

        let mut old_line = hunk_header.old_start_line;
        let mut new_line = hunk_header.new_start_line;

        while idx < lines.len() {
            let raw_line = lines[idx];
            if raw_line.starts_with("@@ ") || raw_line.starts_with("diff --git ") {
                break;
            }
            let Some(first_byte) = raw_line.as_bytes().first().copied() else {
                idx += 1;
                break;
            };

            match first_byte {
                b'\\' => {
                    // "\ No newline at end of file"
                    if let Some(prev) = hunk_lines.last_mut() {
                        prev.no_trailing_newline = true;
                    }
                    idx += 1;
                }
                b'+' => {
                    additions += 1;
                    max_line_number = max_line_number.max(new_line);
                    hunk_lines.push(DiffLine {
                        text: raw_line.to_string(),
                        line_type: DiffLineType::Add,
                        old_line_number: None,
                        new_line_number: Some(new_line),
                        no_trailing_newline: false,
                    });
                    new_line += 1;
                    idx += 1;
                }
                b'-' => {
                    deletions += 1;
                    max_line_number = max_line_number.max(old_line);
                    hunk_lines.push(DiffLine {
                        text: raw_line.to_string(),
                        line_type: DiffLineType::Delete,
                        old_line_number: Some(old_line),
                        new_line_number: None,
                        no_trailing_newline: false,
                    });
                    old_line += 1;
                    idx += 1;
                }
                b' ' => {
                    max_line_number = max_line_number.max(old_line).max(new_line);
                    hunk_lines.push(DiffLine {
                        text: raw_line.to_string(),
                        line_type: DiffLineType::Context,
                        old_line_number: Some(old_line),
                        new_line_number: Some(new_line),
                        no_trailing_newline: false,
                    });
                    old_line += 1;
                    new_line += 1;
                    idx += 1;
                }
                _ => {
                    break;
                }
            }
        }

        hunks.push(DiffHunk {
            header: hunk_header,
            lines: hunk_lines,
        });
    }

    Ok(ParsedDiff {
        header,
        hunks,
        is_binary: false,
        max_line_number,
        additions,
        deletions,
        has_hidden_bidi_chars: has_hidden_bidi_chars(text),
        file_mode_change,
    })
}

/// Parse `@@ -l,s +l,s @@ optional heading`.
fn parse_hunk_header(line: &str) -> Result<DiffHunkHeader, GitError> {
    let rest = line
        .strip_prefix("@@ -")
        .ok_or_else(|| GitError::InvalidArgument(format!("Invalid hunk header: {line}")))?;

    let (ranges_part, heading) = rest
        .split_once(" @@")
        .ok_or_else(|| GitError::InvalidArgument(format!("Invalid hunk header: {line}")))?;

    let (old_range, new_range) = ranges_part
        .split_once(" +")
        .ok_or_else(|| GitError::InvalidArgument(format!("Invalid hunk range: {line}")))?;

    let (old_start_line, old_line_count) = parse_range(old_range, line)?;
    let (new_start_line, new_line_count) = parse_range(new_range, line)?;

    Ok(DiffHunkHeader {
        old_start_line,
        old_line_count,
        new_start_line,
        new_line_count,
        heading: heading.trim().to_string(),
    })
}

fn parse_range(range: &str, full_line: &str) -> Result<(usize, usize), GitError> {
    if let Some((start_s, count_s)) = range.split_once(',') {
        let start = start_s
            .parse::<usize>()
            .map_err(|_| GitError::InvalidArgument(format!("Invalid hunk line: {full_line}")))?;
        let count = count_s
            .parse::<usize>()
            .map_err(|_| GitError::InvalidArgument(format!("Invalid hunk count: {full_line}")))?;
        Ok((start, count))
    } else {
        let start = range
            .parse::<usize>()
            .map_err(|_| GitError::InvalidArgument(format!("Invalid hunk line: {full_line}")))?;
        Ok((start, 1))
    }
}

/// Build a `FileDiff` from raw `git diff` bytes, enforcing size and line-length guards.
fn build_file_diff(
    raw: &[u8],
    repo_path: &Path,
    file_path: &str,
    force_large: bool,
) -> Result<FileDiff, GitError> {
    if raw.len() > MAX_DIFF_BUFFER_SIZE {
        return Ok(FileDiff::Unrenderable {
            reason: format!(
                "Diff exceeds maximum supported size ({:.1} MB)",
                raw.len() as f64 / 1_000_000.0
            ),
        });
    }

    if raw.is_empty() {
        return Ok(FileDiff::Empty {
            note: "No textual changes to display".to_string(),
        });
    }

    if !force_large && raw.len() >= MAX_REASONABLE_DIFF_SIZE {
        return Ok(FileDiff::LargeText {
            byte_size: raw.len(),
            parsed: None,
        });
    }

    let text = String::from_utf8_lossy(raw);
    let parsed = parse_unified_diff(&text)?;

    if parsed.is_binary {
        let file_size = std::fs::metadata(repo_path.join(file_path))
            .ok()
            .map(|m| m.len());
        return Ok(FileDiff::Binary { file_size });
    }

    if !force_large && is_diff_too_large(&parsed) {
        return Ok(FileDiff::LargeText {
            byte_size: raw.len(),
            parsed: None,
        });
    }

    if parsed.hunks.is_empty() {
        let note = if let Some(mode) = &parsed.file_mode_change {
            format!("File mode changed ({mode})")
        } else {
            "Empty file or no textual differences".to_string()
        };
        return Ok(FileDiff::Empty { note });
    }

    Ok(FileDiff::Text(parsed))
}

fn is_diff_too_large(diff: &ParsedDiff) -> bool {
    diff.hunks
        .iter()
        .flat_map(|h| h.lines.iter())
        .any(|l| l.text.len() > MAX_CHARACTERS_PER_LINE)
}

/// Compute unified diff for a working-directory or staged file.
pub fn get_working_diff(
    repo_path: &Path,
    file: &FileStatusEntry,
    scope: DiffScope,
    is_unborn_head: bool,
    force_large: bool,
) -> Result<FileDiff, GitError> {
    let mut args: Vec<String> = vec![
        "diff".to_string(),
        "--no-ext-diff".to_string(),
        "--no-color".to_string(),
    ];

    let exit_codes: &[i32] = match scope {
        DiffScope::Staged => {
            args.push("--cached".to_string());
            if is_unborn_head {
                args.push(NULL_TREE_SHA.to_string());
            }
            args.push("--".to_string());
            args.push(file.path.clone());
            if let Some(old_path) = &file.old_path {
                args.push(old_path.clone());
            }
            &[0]
        }
        DiffScope::Unstaged => {
            if file.kind == FileStatusKind::Untracked {
                // `git diff --no-index -- /dev/null <path>` exits 0 (no diff) or 1 (diff found).
                args.push("--no-index".to_string());
                args.push("--".to_string());
                args.push("/dev/null".to_string());
                args.push(file.path.clone());
                &[0, 1]
            } else {
                args.push("--".to_string());
                args.push(file.path.clone());
                &[0]
            }
        }
    };

    let output = run_git(
        repo_path,
        &args,
        GitExecOptions::with_exit_codes(exit_codes),
    )?;
    build_file_diff(&output.stdout, repo_path, &file.path, force_large)
}

/// Compute unified diff for a file in a historical commit.
pub fn get_commit_file_diff(
    repo_path: &Path,
    commit_sha: &str,
    path: &str,
    old_path: Option<&str>,
    force_large: bool,
) -> Result<FileDiff, GitError> {
    let mut args: Vec<String> = vec![
        "log".to_string(),
        commit_sha.to_string(),
        "-m".to_string(),
        "-1".to_string(),
        "--first-parent".to_string(),
        "--patch".to_string(),
        "--format=".to_string(),
        "--no-color".to_string(),
        "--".to_string(),
        path.to_string(),
    ];

    if let Some(old) = old_path {
        args.push(old.to_string());
    }

    let output = run_git(repo_path, &args, GitExecOptions::with_exit_codes(&[0]))?;
    build_file_diff(&output.stdout, repo_path, path, force_large)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_unified_diff() {
        let raw = "\
diff --git a/hello.rs b/hello.rs
index 1111111..2222222 100644
--- a/hello.rs
+++ b/hello.rs
@@ -1,3 +1,4 @@ fn main()
 fn main() {
-    println!(\"old\");
+    println!(\"new\");
+    println!(\"extra\");
 }
";
        let diff = parse_unified_diff(raw).unwrap();
        assert!(!diff.is_binary);
        assert_eq!(diff.additions, 2);
        assert_eq!(diff.deletions, 1);
        assert_eq!(diff.hunks.len(), 1);
        assert_eq!(diff.hunks[0].header.old_start_line, 1);
        assert_eq!(diff.hunks[0].header.old_line_count, 3);
        assert_eq!(diff.hunks[0].header.new_start_line, 1);
        assert_eq!(diff.hunks[0].header.new_line_count, 4);
        assert_eq!(diff.hunks[0].header.heading, "fn main()");
        assert_eq!(diff.hunks[0].lines.len(), 6); // header + 5 lines
    }

    #[test]
    fn parses_binary_diff() {
        let raw = "\
diff --git a/img.png b/img.png
index 1111111..2222222 100644
Binary files a/img.png and b/img.png differ
";
        let diff = parse_unified_diff(raw).unwrap();
        assert!(diff.is_binary);
        assert!(diff.hunks.is_empty());
    }

    #[test]
    fn parses_no_newline_marker_and_single_line_hunk() {
        let raw = "\
diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-foo
\\ No newline at end of file
+bar
\\ No newline at end of file
";
        let diff = parse_unified_diff(raw).unwrap();
        assert_eq!(diff.hunks[0].header.old_line_count, 1);
        assert_eq!(diff.hunks[0].header.new_line_count, 1);
        assert!(diff.hunks[0].lines[1].no_trailing_newline);
        assert!(diff.hunks[0].lines[2].no_trailing_newline);
    }

    #[test]
    fn detects_hidden_bidi_chars() {
        assert!(has_hidden_bidi_chars("safe \u{202E} sneaky"));
        assert!(!has_hidden_bidi_chars("normal ascii & unicode: café"));
    }
}
