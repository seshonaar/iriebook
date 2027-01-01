//! Native Git synchronization, staging, and commits.
//!
//! Non-destructive: never guess that locks or recovery state are stale.

use crate::resource_access::traits::{PullRebaseConflict, PullRebaseOutcome};
use crate::utilities::error::IrieBookError;
use base64::Engine;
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

/// Initialize a local repository without configuring any remote.
pub(super) fn initialize_repository(repo_path: &Path) -> Result<(), IrieBookError> {
    let output = run(repo_path, &["init"])?;
    if !output.status.success() {
        return Err(IrieBookError::Git(format!(
            "Git init failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

/// Set repository-local fallback identity only when Git has no identity configured.
pub(super) fn ensure_local_commit_identity(repo_path: &Path) -> Result<(), IrieBookError> {
    for (key, fallback) in [("user.name", "IrieBook"), ("user.email", "iriebook@local")] {
        let current = run(repo_path, &["config", "--get", key])?;
        let present =
            current.status.success() && !String::from_utf8_lossy(&current.stdout).trim().is_empty();
        if !present {
            checked(repo_path, &["config", "--local", key, fallback])?;
        }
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

pub(super) fn add_all(repo_path: &Path) -> Result<(), IrieBookError> {
    ensure_idle(repo_path)?;
    checked(repo_path, &["add", "-A"])?;
    Ok(())
}

pub(super) fn commit(repo_path: &Path, message: &str) -> Result<String, IrieBookError> {
    ensure_idle(repo_path)?;
    let staged = run(repo_path, &["diff", "--cached", "--quiet"])?;
    match staged.status.code() {
        Some(0) => return Err(IrieBookError::Git("Nothing to commit".into())),
        Some(1) => {}
        _ => {
            return Err(IrieBookError::Git(format!(
                "Failed to inspect staged changes: {}",
                String::from_utf8_lossy(&staged.stderr).trim()
            )));
        }
    }
    checked(repo_path, &["commit", "-m", message])?;
    let head = checked(repo_path, &["rev-parse", "HEAD"])?;
    String::from_utf8(head.stdout)
        .map(|hash| hash.trim().to_string())
        .map_err(|_| IrieBookError::Git("Commit hash is not UTF-8".into()))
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

/// Removes the `user:password@` part of an http(s) remote URL.
///
/// Returns `None` when the URL carries no credentials or is not http(s); ssh and file
/// remotes authenticate differently and are left untouched.
pub(super) fn without_credentials(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let at = rest.find('@')?;
    // Only text before the first path segment can be user information; an '@' inside
    // the repository path belongs to the path.
    let first_slash = rest.find('/').unwrap_or(rest.len());
    if at > first_slash {
        return None;
    }
    Some(format!("{scheme}://{}", &rest[at + 1..]))
}

/// A clone must never persist the credential it authenticated with. Gitoxide stores the
/// URL it was handed, so every clone ends here.
pub(super) fn strip_remote_credentials(repo_path: &Path) -> Result<(), IrieBookError> {
    let output = run(repo_path, &["remote", "get-url", "origin"])?;
    if !output.status.success() {
        // No origin means no stored credential.
        return Ok(());
    }
    let current = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if let Some(clean) = without_credentials(&current) {
        checked(repo_path, &["remote", "set-url", "origin", &clean])?;
    }
    Ok(())
}

/// GitHub accepts a token as the password of any username over HTTP basic auth.
fn authorization_header(token: &str) -> String {
    let encoded =
        base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{token}"));
    format!("Authorization: Basic {encoded}")
}

fn git_state_exists(repo_path: &Path, state: &str) -> Result<bool, IrieBookError> {
    let output = checked(repo_path, &["rev-parse", "--git-path", state])?;
    let path = String::from_utf8(output.stdout)
        .map_err(|_| IrieBookError::Git("Git state path is not UTF-8".into()))?;
    repo_path
        .join(path.trim_end_matches(['\r', '\n']))
        .try_exists()
        .map_err(|e| IrieBookError::Git(format!("Cannot inspect Git operation state: {e}")))
}

fn conflicted_files(repo_path: &Path) -> Result<Vec<String>, IrieBookError> {
    let output = checked(repo_path, &["ls-files", "--unmerged", "-z"])?;
    let mut files = Vec::new();
    for entry in output.stdout.split(|byte| *byte == 0) {
        let Some(tab) = entry.iter().position(|byte| *byte == b'\t') else {
            continue;
        };
        files.push(
            String::from_utf8_lossy(&entry[tab + 1..])
                .trim_end_matches(['\r', '\n'])
                .to_string(),
        );
    }
    files.sort();
    files.dedup();
    Ok(files)
}

pub(super) fn pull_rebase(
    repo_path: &Path,
    token: &str,
) -> Result<PullRebaseOutcome, IrieBookError> {
    // Guard direct callers as well as RepositoryManager's sync path.
    prepare(repo_path)?;
    let branch = checked(repo_path, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let branch = String::from_utf8(branch.stdout)
        .map_err(|_| IrieBookError::Git("Branch name is not UTF-8".into()))?;
    let branch = branch.trim().to_string();
    if token.is_empty() {
        checked(repo_path, &["fetch", "origin"])?;
    } else {
        // Pass the credential for this one command only: never in the URL (FETCH_HEAD
        // records it) and never in the configuration.
        let header = format!("http.extraheader={}", authorization_header(token));
        checked(repo_path, &["-c", &header, "fetch", "origin"])?;
    }
    let remote_branch = format!("refs/remotes/origin/{branch}");
    let exists = run(
        repo_path,
        &["show-ref", "--verify", "--quiet", &remote_branch],
    )?;
    if exists.status.code() == Some(1) {
        return Ok(PullRebaseOutcome::UpToDate); // Empty remote or a new local branch awaiting its first push.
    }
    if !exists.status.success() {
        return Err(IrieBookError::Git(
            "Failed to inspect the remote branch".into(),
        ));
    }

    // A fast-forward or already-contained local branch needs no history rewrite.
    let ancestor = run(
        repo_path,
        &["merge-base", "--is-ancestor", &remote_branch, "HEAD"],
    )?;
    match ancestor.status.code() {
        Some(0) => return Ok(PullRebaseOutcome::UpToDate),
        Some(1) => {}
        _ => {
            return Err(IrieBookError::Git(format!(
                "Failed to compare local and remote branches: {}",
                String::from_utf8_lossy(&ancestor.stderr).trim()
            )));
        }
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
    if output.status.success() {
        return Ok(PullRebaseOutcome::Rebased);
    }

    let files = conflicted_files(repo_path)?;
    let in_progress = git_state_exists(repo_path, "rebase-merge")?
        || git_state_exists(repo_path, "rebase-apply")?;
    if in_progress {
        let abort = run(repo_path, &["rebase", "--abort"])?;
        if !abort.status.success() {
            return Err(IrieBookError::Git(format!(
                "Rebase stopped and could not be aborted. Resolve or abort it externally. Recovery state was preserved.\n{}\n{}\nAbort error: {}",
                String::from_utf8_lossy(&output.stdout).trim(),
                String::from_utf8_lossy(&output.stderr).trim(),
                String::from_utf8_lossy(&abort.stderr).trim(),
            )));
        }
    }
    if !files.is_empty() {
        let remote_ref = format!("origin/{branch}");
        return Ok(PullRebaseOutcome::Conflict(PullRebaseConflict {
            repository_path: repo_path.display().to_string(),
            branch,
            remote_ref,
            files,
        }));
    }
    Err(IrieBookError::Git(format!(
        "Rebase stopped and was canceled. Recovery state was restored.\n{}\n{}",
        String::from_utf8_lossy(&output.stdout).trim(),
        String::from_utf8_lossy(&output.stderr).trim(),
    )))
}

/// Push the current branch through the configured `origin` remote.
///
/// The credential is supplied for this command only via an HTTP header, never
/// embedded in a URL. Pushing through `origin` lets Git update the local
/// remote-tracking branch so status becomes clean immediately after push.
pub(super) fn push(repo_path: &Path, token: &str) -> Result<(), IrieBookError> {
    ensure_idle(repo_path)?;
    let header =
        (!token.is_empty()).then(|| format!("http.extraheader={}", authorization_header(token)));
    let mut args = Vec::new();
    if let Some(header) = &header {
        args.push("-c");
        args.push(header.as_str());
    }
    args.extend(["push", "origin", "HEAD"]);
    let output = run(repo_path, &args)?;
    if !output.status.success() {
        return Err(IrieBookError::Git(format!(
            "Push failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}
