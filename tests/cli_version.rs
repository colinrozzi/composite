//! `packr --version` and `pact --version` print the crate's version.

use std::process::Command;

fn version_of(bin: &str) -> String {
    let out = Command::new(bin).arg("--version").output().expect("run");
    assert!(
        out.status.success(),
        "{bin} --version: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8")
}

#[test]
fn packr_prints_its_version() {
    assert_eq!(
        version_of(env!("CARGO_BIN_EXE_packr")),
        concat!("packr ", env!("CARGO_PKG_VERSION"), "\n")
    );
}

#[test]
fn pact_prints_its_version() {
    assert_eq!(
        version_of(env!("CARGO_BIN_EXE_pact")),
        concat!("pact ", env!("CARGO_PKG_VERSION"), "\n")
    );
}
