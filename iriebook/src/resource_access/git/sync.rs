//! Non-destructive Git synchronization. Never guess that locks or recovery state are stale.

use crate::utilities::error::IrieBookError;
use std::path::Path;
use std::process::{Command, Output};

fn run(repo_path: &Path, args: &[&str]) -> Result<Output, IrieBookError> {
    Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .current_dir(repo_path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| IrieBookError::Git(format!("Failed to execute Git: {e}")))
}

fn checked(repo_path: &Path, args: &[&str]) -> Result<Output, IrieBookError> {
    let output = run(repo_path, args)?;
    if !output.status.success() {
        return Err(IrieBookError::Git(format!(
            "Git {} failed: {}",
            args.first().unwrap_or(&"operation"),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output)
}

/// Also used before staging/committing/pushing, so Save cannot commit a partial resolution.
pub(super) fn ensure_idle(repo_path: &Path) -> Result<(), IrieBookError> {
    for state in [
        "index.lock",
        "HEAD.lock",
        "rebase-merge",
        "rebase-apply",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "sequencer",
        "BISECT_LOG",
    ] {
        // --git-path handles both ordinary repositories and linked worktrees.
        let output = checked(repo_path, &["rev-parse", "--git-path", state])?;
        let path = String::from_utf8(output.stdout)
            .map_err(|_| IrieBookError::Git("Git state path is not UTF-8".into()))?;
        if repo_path
            .join(path.trim_end_matches(['\r', '\n']))
            .try_exists()
            .map_err(|e| IrieBookError::Git(format!("Cannot inspect Git operation state: {e}")))?
        {
            return Err(IrieBookError::Git(format!(
                "Git operation or lock ({state}) is still present. Finish or abort the operation externally before saving or syncing; no files were discarded."
            )));
        }
    }
    let unmerged = checked(repo_path, &["ls-files", "--unmerged", "-z"])?;
    if !unmerged.stdout.is_empty() {
        return Err(IrieBookError::Git(
            "Unresolved Git conflicts. Resolve them externally before saving or syncing; no files were discarded.".into(),
        ));
    }
    Ok(())
}

pub(super) fn has_uncommitted_changes(repo_path: &Path) -> Result<bool, IrieBookError> {
    // Unlike an index/worktree-only comparison, porcelain includes staged changes.
    // -z handles unusual filenames and --no-optional-locks avoids rewriting the index.
    let output = checked(
        repo_path,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    Ok(!output.stdout.is_empty())
}

pub(super) fn prepare(repo_path: &Path) -> Result<(), IrieBookError> {
    ensure_idle(repo_path)?;
    if has_uncommitted_changes(repo_path)? {
        return Err(IrieBookError::Git(
            "Save local changes using Save to GitHub before syncing (including new project files). Local files and staged changes have been preserved.".into(),
        ));
    }
    Ok(())
}

pub(super) fn pull_rebase(repo_path: &Path) -> Result<(), IrieBookError> {
    // Guard direct callers as well as RepositoryManager's sync path.
    prepare(repo_path)?;
    let branch = checked(repo_path, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let branch = String::from_utf8(branch.stdout)
        .map_err(|_| IrieBookError::Git("Branch name is not UTF-8".into()))?;
    checked(repo_path, &["fetch", "origin"])?;
    let remote_branch = format!("refs/remotes/origin/{}", branch.trim());
    let exists = run(
        repo_path,
        &["show-ref", "--verify", "--quiet", &remote_branch],
    )?;
    if exists.status.code() == Some(1) {
        return Ok(()); // Empty remote or a new local branch awaiting its first push.
    }
    if !exists.status.success() {
        return Err(IrieBookError::Git(
            "Failed to inspect the remote branch".into(),
        ));
    }

    // Never auto-resolve conflicts or use configured autostash/rerere to hide them.
    let output = run(
        repo_path,
        &[
            "-c",
            "rerere.enabled=false",
            "rebase",
            "--no-autostash",
            "--no-update-refs",
            &remote_branch,
        ],
    )?;
    if !output.status.success() {
        return Err(IrieBookError::Git(format!(
            "Rebase stopped. Resolve conflicts and continue or abort externally, then Refresh and sync again. Recovery state was preserved.\n{}\n{}",
            String::from_utf8_lossy(&output.stdout).trim(),
            String::from_utf8_lossy(&output.stderr).trim(),
        )));
    }
    Ok(())
}
