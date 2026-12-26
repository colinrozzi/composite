//! CI guard for cross-file `use` imports (`packages/use-consumer`).
//!
//! `consumer.pact` does `use "../use-shared.pact".{entry}`; the macro must
//! resolve the path (relative to consumer.pact), read + parse the shared file,
//! pull `entry` PLUS its transitive same-file deps (`msg`, `kind`), and generate
//! them locally. If this builds, cross-file single-sourcing works.

mod common;
use common::build_package;

#[test]
fn cross_file_use_imports_compile() {
    build_package("use-consumer");
}
