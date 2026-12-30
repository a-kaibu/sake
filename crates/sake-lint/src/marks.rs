//! 文書に書いた証拠の印 (`@test`・`@kani`) が、実在する試験と証明を指す (docs/contracts.md)。

use std::collections::BTreeSet;

use crate::{Repo, Report};

/// ゲストの一覧。golden のあるゲストごとの試験は、ここから作られる (crates/sake/tests/guests.rs)。
const GUESTS: &str = "guest/guests.toml";
/// ゲストの名前の下に作られる試験。
const COMPARED: [&str; 3] = ["the_default_host_matches_windows", "the_japanese_host_matches_windows", "any_working_host_matches_windows"];

/// 印の名前は、関数の名前か、`crate::binary module::関数の名前`。ゲストごとの試験は、関数の一つ上がゲストの名前。
pub(crate) fn evidence(repo: &Repo, report: &mut Report) {
    let guests: BTreeSet<&str> = repo.text(GUESTS).lines().filter_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"')).collect();
    let names: BTreeSet<&str> = repo.rust().flat_map(|(_, text)| text.split("fn ").skip(1).filter_map(|rest| rest.split(['(', '<']).next()).chain(rows(text))).collect();
    for (path, text) in repo.product() {
        for (line, doc) in crate::numbered(text).filter(|(_, line)| line.trim_start().starts_with("//")) {
            for mark in ["@test(", "@kani("] {
                for (name, _) in doc.split(mark).skip(1).filter_map(|rest| rest.split_once(')')) {
                    let mut parts = name.rsplit([' ', ':']).filter(|part| !part.is_empty());
                    let (last, above) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                    let compared = name.starts_with("sake::guests ") && COMPARED.contains(&last);
                    if !(names.contains(last) && (!compared || guests.contains(above))) {
                        report.add(path, line, format!("{mark}{name}): そういう試験・証明は無い"));
                    }
                }
            }
        }
    }
}

/// `guests!( 名前: …, )` の一覧 (行の終わりで開き、行の始めの `)` で閉じる) が作る試験の名前。
fn rows(text: &str) -> impl Iterator<Item = &str> {
    let mut listed = false;
    text.lines().filter_map(move |line| {
        if line.ends_with("guests!(") {
            listed = true;
        } else if line.starts_with(')') {
            listed = false;
        }
        let (name, _) = line.trim_start().split_once(": ")?;
        (listed && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')).then_some(name)
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn marks_point_at_tests_and_proofs_that_exist() {
        let marked = "/// @test(real) @kani(gone)\n/// @test(a::b m::real) @test(a::b m::other)\n/// @test(sake::guests hello::the_default_host_matches_windows)\n/// @test(sake::guests gone::the_default_host_matches_windows)\n/// @test(sake::guests japan::hello::the_japanese_host_matches_windows)\n/// @test(sake::guests japan::gone::the_japanese_host_matches_windows)\n/// @test(a::dst rowed) @test(a::dst unrowed)\nfn f() {}\n";
        let tests = "#[test]\nfn real() {}\nfn the_default_host_matches_windows() {}\nfn the_japanese_host_matches_windows() {}\nguests!(\n    rowed: i386(x),\n);\nunrowed: not a test\n";
        let files = [("crates/a/src/lib.rs", marked), ("crates/a/tests/b.rs", tests), ("guest/guests.toml", "[[guest]]\nname = \"hello\"\n")];
        assert_eq!(found("evidence-marks", &files), ["crates/a/src/lib.rs:1", "crates/a/src/lib.rs:2", "crates/a/src/lib.rs:4", "crates/a/src/lib.rs:6", "crates/a/src/lib.rs:7"]);
    }
}
