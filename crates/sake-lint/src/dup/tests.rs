//! 重複の見つけ方の試験。

use crate::tests::{found, sample};
use crate::Report;

/// 関数 `name`。局所の名前は `local`、中の値は `value`。前に別の文 `before` を置く。
fn function(name: &str, local: &str, value: &str, before: &str) -> String {
    let steps = ["one", "two", "three", "four", "five", "six"].map(|step| format!("    {local} = {step}({local}, {value})?.checked_mul(other).ok_or(Lost)?;\n")).concat();
    format!("fn {name}(mut {local}: u32) -> Result<u32, Lost> {{\n{before}{steps}    Ok({local})\n}}\n")
}

/// 二つのファイルの間に見つけた重複の種類と、場所の数。
fn kinds(first: &str, second: &str) -> Vec<(&'static str, usize)> {
    let repo = sample(&[("crates/a/src/lib.rs", first), ("crates/b/src/lib.rs", second)]);
    super::groups(&repo, &mut Report::new("dup")).into_iter().map(|(kind, sites)| (kind.name(), sites.len())).collect()
}

#[test]
fn each_kind_of_copy_is_found_once() {
    let source = function("a", "x", "1", "");
    let table = |name: &str| format!("const {name}: [u8; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 9];");
    let copies = [
        ("exact", source.clone(), function("b", "x", "1", "")),
        ("renamed", source.clone(), function("b", "y", "1", "")),
        ("fragment", source.clone(), function("b", "x", "1", "    start();\n")),
        ("shaped", source, function("b", "y", "2", "    start();\n")),
        ("table", table("A"), table("B")),
    ];
    for (kind, first, second) in &copies {
        assert_eq!(kinds(first, second), [(*kind, 2)]);
    }
    assert_eq!(kinds(&copies[0].1, "fn b() {}"), []);
}

#[test]
fn a_listed_copy_needs_a_reason_and_must_still_be_a_copy() {
    let (a, b) = (function("a", "x", "1", ""), function("b", "x", "1", ""));
    let with = |rows: &str| found("dup", &[("crates/a/src/lib.rs", &a), ("crates/b/src/lib.rs", &b), ("docs/dup-known.tsv", rows)]);
    let row = "exact\tcrates/a/src/lib.rs#a crates/b/src/lib.rs#b\t";
    assert_eq!(with(&format!("{row}why\n")), [""; 0]);
    assert_eq!(with(&format!("{row}\n")), ["docs/dup-known.tsv:1", "crates/a/src/lib.rs:1"]);
    assert_eq!(with(&format!("{row}why\nexact\tx#a y#b\twhy\n")), ["docs/dup-known.tsv:2"]);
}
