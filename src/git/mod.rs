pub mod branches;
pub mod client;
pub mod commit;
pub mod diff;
pub mod log;
pub mod remote;
pub mod staging;
pub mod status;

#[cfg(test)]
mod integration_tests {
    use std::fs;
    use std::path::Path;

    use tempfile::TempDir;

    use crate::git::branches::{
        checkout_branch, create_branch, delete_local_branch, list_branches,
    };
    use crate::git::client::{run_git_ok, validate_repository};
    use crate::git::commit::{CommitOptions, create_commit, undo_last_commit};
    use crate::git::diff::{DiffScope, FileDiff, get_commit_file_diff, get_working_diff};
    use crate::git::log::{get_commit_changed_files, get_commits};
    use crate::git::remote::{
        add_remote, clone_repository, fetch, init_repository, list_remotes, pull, push,
    };
    use crate::git::staging::{stage_all, stage_file, unstage_all, unstage_file};
    use crate::git::status::{FileStatusKind, get_status};

    fn configure_test_user(repo: &Path) {
        run_git_ok(repo, ["config", "user.name", "Test User"]).unwrap();
        run_git_ok(repo, ["config", "user.email", "test@example.com"]).unwrap();
        run_git_ok(repo, ["config", "commit.gpgsign", "false"]).unwrap();
    }

    #[test]
    fn full_local_workflow_status_stage_commit_undo_diff_branches() {
        let dir = TempDir::new().unwrap();
        let repo = dir.path();

        // 1. Init repository
        init_repository(repo, Some("main")).unwrap();
        configure_test_user(repo);
        assert!(validate_repository(repo).is_ok());

        // Unborn HEAD status
        let status = get_status(repo).unwrap();
        assert!(status.is_unborn_head);
        assert_eq!(status.current_branch.as_deref(), Some("main"));
        assert!(get_commits(repo, None, Some(10), None).unwrap().is_empty());

        // 2. Create files, inspect untracked diff, stage & unstage on unborn HEAD
        fs::write(repo.join("README.md"), "# gitfast\nhello\n").unwrap();
        fs::write(repo.join("notes.txt"), "draft\n").unwrap();

        let status = get_status(repo).unwrap();
        assert_eq!(status.files.len(), 2);
        let readme_entry = status.files.iter().find(|f| f.path == "README.md").unwrap();
        assert_eq!(readme_entry.kind, FileStatusKind::Untracked);

        let diff = get_working_diff(repo, readme_entry, DiffScope::Unstaged, true, false).unwrap();
        match diff {
            FileDiff::Text(parsed) => {
                assert_eq!(parsed.additions, 2);
                assert_eq!(parsed.deletions, 0);
            }
            other => panic!("Expected text diff for untracked file, got {other:?}"),
        }

        // Stage individual file & inspect staged diff on unborn HEAD
        stage_file(repo, "README.md").unwrap();
        let status = get_status(repo).unwrap();
        assert_eq!(status.staged_files().len(), 1);
        assert_eq!(status.unstaged_files().len(), 1);

        let staged_readme = status.files.iter().find(|f| f.path == "README.md").unwrap();
        let staged_diff =
            get_working_diff(repo, staged_readme, DiffScope::Staged, true, false).unwrap();
        assert!(matches!(staged_diff, FileDiff::Text(d) if d.additions == 2));

        // Unstage on unborn HEAD
        unstage_file(repo, "README.md", true).unwrap();
        let status = get_status(repo).unwrap();
        assert_eq!(status.staged_files().len(), 0);

        // Stage all and create initial commit
        stage_all(repo).unwrap();
        let sha1 = create_commit(
            repo,
            "Initial commit",
            "Added README and notes",
            &CommitOptions::default(),
        )
        .unwrap();
        assert_eq!(sha1.len(), 40);

        // 3. Undo initial commit -> back to unborn HEAD with message returned
        let undone = undo_last_commit(repo).unwrap();
        assert_eq!(undone.summary, "Initial commit");
        assert_eq!(undone.body, "Added README and notes");
        let status = get_status(repo).unwrap();
        assert!(status.is_unborn_head);

        // Re-commit initial commit
        stage_all(repo).unwrap();
        create_commit(repo, "Initial commit", "", &CommitOptions::default()).unwrap();

        // 4. Modify file, create second commit, inspect history & commit diff
        fs::write(repo.join("README.md"), "# gitfast\nhello rust\n").unwrap();
        stage_file(repo, "README.md").unwrap();
        let sha2 = create_commit(
            repo,
            "Update README",
            "Mentions Rust",
            &CommitOptions::default(),
        )
        .unwrap();

        let commits = get_commits(repo, None, Some(10), None).unwrap();
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].sha, sha2);
        assert_eq!(commits[0].summary, "Update README");

        let changeset = get_commit_changed_files(repo, &sha2).unwrap();
        assert_eq!(changeset.files.len(), 1);
        assert_eq!(changeset.files[0].path, "README.md");
        assert_eq!(changeset.lines_added, 1);
        assert_eq!(changeset.lines_deleted, 1);

        let cdiff = get_commit_file_diff(repo, &sha2, "README.md", None, false).unwrap();
        assert!(matches!(cdiff, FileDiff::Text(d) if d.additions == 1 && d.deletions == 1));

        // Undo second commit (normal reset --mixed)
        let undone2 = undo_last_commit(repo).unwrap();
        assert_eq!(undone2.summary, "Update README");
        let status = get_status(repo).unwrap();
        assert!(!status.is_unborn_head);
        assert_eq!(status.unstaged_files().len(), 1);

        // Unstage all works cleanly even when nothing staged
        stage_all(repo).unwrap();
        unstage_all(repo, false).unwrap();
        assert_eq!(get_status(repo).unwrap().staged_files().len(), 0);
        stage_all(repo).unwrap();
        create_commit(repo, "Update README again", "", &CommitOptions::default()).unwrap();

        // 5. Branch creation, renaming, switching, deletion, detached HEAD
        create_branch(repo, "feature/ui", None, true).unwrap();
        crate::git::branches::rename_branch(repo, "feature/ui", "feature/native-ui").unwrap();
        let branches = list_branches(repo).unwrap();
        assert_eq!(branches.len(), 2);
        assert!(
            branches
                .iter()
                .any(|b| b.name == "feature/native-ui" && b.is_head)
        );

        let main_branch = branches.iter().find(|b| b.name == "main").unwrap().clone();
        checkout_branch(repo, &main_branch).unwrap();
        assert_eq!(
            get_status(repo).unwrap().current_branch.as_deref(),
            Some("main")
        );

        delete_local_branch(repo, "feature/native-ui", false).unwrap();
        assert_eq!(list_branches(repo).unwrap().len(), 1);

        // Detached HEAD
        let head_sha = get_commits(repo, None, Some(1), None).unwrap()[0]
            .sha
            .clone();
        run_git_ok(repo, ["checkout", "--detach", &head_sha]).unwrap();
        let detached = get_status(repo).unwrap();
        assert!(detached.is_detached_head);
        assert_eq!(detached.current_branch, None);
    }

    #[test]
    fn remote_clone_fetch_push_pull_workflow() {
        let dir = TempDir::new().unwrap();
        let bare = dir.path().join("remote.git");
        fs::create_dir_all(&bare).unwrap();
        run_git_ok(&bare, ["init", "--bare", "-b", "main"]).unwrap();

        // Repo A initializes and pushes to bare remote
        let repo_a = dir.path().join("repo_a");
        init_repository(&repo_a, Some("main")).unwrap();
        configure_test_user(&repo_a);
        add_remote(&repo_a, "origin", &bare.to_string_lossy()).unwrap();
        assert_eq!(list_remotes(&repo_a).unwrap().len(), 1);

        fs::write(repo_a.join("hello.txt"), "v1\n").unwrap();
        stage_all(&repo_a).unwrap();
        create_commit(&repo_a, "v1", "", &CommitOptions::default()).unwrap();
        push(&repo_a, "origin", "main", false, false).unwrap();

        // Repo B clones bare remote
        let repo_b = dir.path().join("repo_b");
        clone_repository(&bare.to_string_lossy(), &repo_b).unwrap();
        configure_test_user(&repo_b);
        assert_eq!(
            fs::read_to_string(repo_b.join("hello.txt")).unwrap(),
            "v1\n"
        );

        // Repo A commits & pushes v2
        fs::write(repo_a.join("hello.txt"), "v2\n").unwrap();
        stage_all(&repo_a).unwrap();
        create_commit(&repo_a, "v2", "", &CommitOptions::default()).unwrap();
        push(&repo_a, "origin", "main", true, false).unwrap();

        // Repo B fetches -> sees behind = 1, then pulls -> behind = 0 and file updated
        fetch(&repo_b, "origin").unwrap();
        let st_before = get_status(&repo_b).unwrap();
        assert_eq!(st_before.ahead_behind.unwrap().behind, 1);

        pull(&repo_b, "origin").unwrap();
        let st_after = get_status(&repo_b).unwrap();
        assert_eq!(st_after.ahead_behind.unwrap().behind, 0);
        assert_eq!(
            fs::read_to_string(repo_b.join("hello.txt")).unwrap(),
            "v2\n"
        );
    }
}
