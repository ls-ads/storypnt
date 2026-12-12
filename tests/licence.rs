//! storypnt is free software under a copyleft licence (ENG-009), and the
//! two places that say which licence agree: the `license` field in
//! Cargo.toml, which crates.io and packagers read, and the LICENSE file,
//! which a person reads.

use std::fs;
use std::path::Path;

/// The licences storypnt may be under, by their SPDX id, with words found
/// only in each one's full text. All are copyleft: a permissive licence
/// is not in the list, so moving to one fails here.
const COPYLEFT: [(&str, &[&str]); 4] = [
    (
        "GPL-3.0-only",
        &["GNU GENERAL PUBLIC LICENSE", "Version 3, 29 June 2007"],
    ),
    (
        "GPL-3.0-or-later",
        &["GNU GENERAL PUBLIC LICENSE", "Version 3, 29 June 2007"],
    ),
    (
        "AGPL-3.0-only",
        &["GNU AFFERO GENERAL PUBLIC LICENSE", "Version 3, 19 November 2007"],
    ),
    (
        "AGPL-3.0-or-later",
        &["GNU AFFERO GENERAL PUBLIC LICENSE", "Version 3, 19 November 2007"],
    ),
];

fn read(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
    fs::read_to_string(&path).unwrap_or_else(|_| panic!("{name} should be readable"))
}

/// The value of `license = "..."` in Cargo.toml's package table.
fn cargo_licence() -> String {
    let manifest = read("Cargo.toml");
    let line = manifest
        .lines()
        .find(|line| line.trim_start().starts_with("license ") || line.trim_start().starts_with("license="))
        .expect("Cargo.toml should name a licence");
    line.split('"')
        .nth(1)
        .expect("the licence should be quoted")
        .to_string()
}

#[test]
fn the_licence_is_copyleft_and_its_text_is_the_one_cargo_names() {
    let named = cargo_licence();
    let (_, marks) = COPYLEFT
        .iter()
        .find(|(id, _)| *id == named)
        .unwrap_or_else(|| panic!("Cargo.toml names {named}, which is not a copyleft licence storypnt may use"));
    let text = read("LICENSE");
    for mark in *marks {
        assert!(text.contains(mark), "LICENSE is not the text of {named}: no \"{mark}\"");
    }
    // The whole text, not a heading over a summary.
    assert!(
        text.contains("END OF TERMS AND CONDITIONS"),
        "LICENSE should hold the licence's full text"
    );
}
