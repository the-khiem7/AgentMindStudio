// Proof 7.5 (second half): the inline-change API of `similar` 3.3.0 behind its `inline` feature,
// which the raw diff needs for the emphasised segments inside a changed line.
use similar::{ChangeTag, TextDiff};

#[test]
fn inline_changes_mark_the_changed_words() {
    let old = "{\n  \"command\": \"ams-fake-tool\",\n  \"args\": [\"--mode\", \"read\"]\n}\n";
    let new = "{\n  \"command\": [\"ams-fake-tool\", \"--mode\", \"read\"]\n}\n";
    let diff = TextDiff::from_lines(old, new);
    let mut emphasised = Vec::new();
    let mut tags = Vec::new();
    for op in diff.ops() {
        for change in diff.iter_inline_changes(op) {
            tags.push(change.tag());
            for (emph, value) in change.iter_strings_lossy() {
                if emph {
                    emphasised.push((change.tag(), value.to_string()));
                }
            }
        }
    }
    println!("tags: {tags:?}");
    println!("emphasised segments: {emphasised:?}");
    assert!(tags.contains(&ChangeTag::Delete) && tags.contains(&ChangeTag::Insert) && tags.contains(&ChangeTag::Equal));
    assert!(!emphasised.is_empty());
}
