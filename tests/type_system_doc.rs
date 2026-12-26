//! `docs/TYPE-SYSTEM.md` describes what exists, so everything it shows as Pact
//! has to parse.

use packr::parse_pact;

#[test]
fn every_pact_block_in_the_type_system_doc_parses() {
    let doc = include_str!("../docs/TYPE-SYSTEM.md");
    let blocks: Vec<&str> = doc
        .split("```pact\n")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .collect();
    assert!(!blocks.is_empty(), "no pact blocks found");

    for block in blocks {
        if let Err(e) = parse_pact(block) {
            panic!("{e}, in:\n{block}");
        }
    }
}
