//! The version in `Cargo.toml` must have a changelog entry. `nix run .#release`
//! refuses without one; this also covers a version bumped by hand, since CI runs
//! it on the pull request and again before publishing.

#[test]
fn the_current_version_has_a_changelog_entry() {
    let changelog = include_str!("../CHANGELOG.md");
    let heading = format!("## v{} (", env!("CARGO_PKG_VERSION"));

    assert!(
        changelog.lines().any(|line| line.starts_with(&heading)),
        "CHANGELOG.md has no `{heading}<date>)` heading"
    );
}
