//! SPK-12 helpers shared by the suite tests (proof code, not product code).

/// Prints one evidence line in a fixed shape so a run can be grepped: `PART <id> | <TST item> | <what> | <detail>`.
pub fn part(id: &str, item: &str, what: &str, detail: &str) {
    println!("PART {id} | {item} | {what} | {detail}");
}

/// Hex string of a byte slice.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
