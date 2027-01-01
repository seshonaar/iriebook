use super::*;

#[test]
fn includes_repository_path_branch_remote_ref_files_and_commands() {
    let instructions = rebase_conflict_instructions(
        "/home/andrei/My Library",
        "master",
        "origin/master",
        &["manuscript.md".to_string(), "chapters/one.md".to_string()],
    );

    assert!(instructions.contains("Repository: /home/andrei/My Library"));
    assert!(instructions.contains("Branch: master"));
    assert!(instructions.contains("Remote branch: origin/master"));
    assert!(instructions.contains("git -C '/home/andrei/My Library' fetch origin"));
    assert!(instructions.contains("git -C '/home/andrei/My Library' rebase 'origin/master'"));
    assert!(instructions.contains("git -C '/home/andrei/My Library' rebase --continue"));
    assert!(instructions.contains("- manuscript.md"));
    assert!(instructions.contains("- chapters/one.md"));
    assert!(instructions.contains("retry Save to GitHub or Get latest"));
}

#[test]
fn safely_quotes_paths_containing_single_quotes() {
    let instructions =
        rebase_conflict_instructions("/tmp/Andrei's Library", "main", "origin/main", &[]);

    assert!(instructions.contains("'/tmp/Andrei'\"'\"'s Library'"));
    assert!(!instructions.contains("Conflicted files from the canceled attempt:"));
}
