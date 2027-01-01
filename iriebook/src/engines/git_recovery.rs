//! Pure formatting for manual Git rebase conflict recovery.

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

/// Build a ready-to-paste recovery prompt for a rebase that IrieBook canceled.
pub fn rebase_conflict_instructions(
    repository_path: &str,
    branch: &str,
    remote_ref: &str,
    files: &[String],
) -> String {
    let quoted_path = shell_quote(repository_path);
    let quoted_remote = shell_quote(remote_ref);
    let mut instructions = format!(
        "IrieBook aborted the automatic Git rebase and restored the repository to its previous local state. Please resolve the rebase conflict in this repository so IrieBook can continue.\n\nRepository: {repository_path}\nBranch: {branch}\nRemote branch: {remote_ref}\n\nRun:\ngit -C {quoted_path} fetch origin\ngit -C {quoted_path} rebase {quoted_remote}\n\nResolve the conflicts, stage each resolved file, then continue:\ngit -C {quoted_path} add <resolved-file>\ngit -C {quoted_path} rebase --continue\n\nWhen the rebase finishes, return to IrieBook and retry Save to GitHub or Get latest."
    );
    if !files.is_empty() {
        instructions.push_str("\n\nConflicted files from the canceled attempt:");
        for file in files {
            instructions.push_str("\n- ");
            instructions.push_str(file);
        }
    }
    instructions
}

#[cfg(test)]
#[path = "git_recovery_tests.rs"]
mod tests;
