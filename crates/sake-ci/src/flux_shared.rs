//! 他の crate の篩型が当てにする、変えた公開の定数と篩型の関数。使う側のファイルを Flux の検査に足す。

use std::collections::BTreeSet;

use crate::change::Change;

/// 他の crate から見える、変えた名前。
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Shared {
    /// 定義する crate。
    pub package: String,
    /// 定数・static・篩型を変えた関数の名前。
    pub name: String,
}

/// `line` の `word` の後の名前。
fn after<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let rest = line.split_once(word)?.1;
    rest.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next().filter(|name| !name.is_empty())
}

/// 変更 `change` で値か型を変えた公開の定数と static、篩型の属性を変えた関数。PR 3420 は sake-guestmem の `TLB_SLOTS` を変え、
/// それを当てにする sake-mem の篩型が壊れたが、変えた crate だけの検査は通った。
#[must_use]
pub fn shared(change: &Change) -> BTreeSet<Shared> {
    let mut found = BTreeSet::new();
    for file in &change.files {
        let Some((package, rest)) = file.path.strip_prefix("crates/").and_then(|path| path.split_once('/')) else { continue };
        let Some(new) = file.new.as_deref().filter(|_| rest.starts_with("src/")) else { continue };
        let old: BTreeSet<&str> = file.old.as_deref().unwrap_or("").lines().map(str::trim).collect();
        let mut attribute = false;
        for line in new.lines().map(str::trim) {
            let changed = !old.contains(line);
            if line.starts_with("#[flux_rs::") {
                attribute |= changed;
                continue;
            }
            let declared = line.starts_with("pub ").then(|| ["const ", "static "].iter().find_map(|word| after(line, word))).flatten().filter(|name| *name != "fn" && changed);
            let refined = attribute.then(|| after(line, "fn ")).flatten().filter(|_| line.starts_with("pub "));
            found.extend(declared.into_iter().chain(refined).map(|name| Shared { package: package.to_owned(), name: name.to_owned() }));
            if !line.starts_with("#[") && !line.starts_with("//") {
                attribute = false;
            }
        }
    }
    found
}

/// `path` の中身 `text` が、他の crate の `shared` のどれかを使うか。crate の名前も書いてあるものに限る (ありふれた名前で全てを拾わない)。
#[must_use]
pub fn uses(path: &str, text: &str, shared: &BTreeSet<Shared>) -> bool {
    let word = |name: &str| text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|found| found == name);
    shared.iter().any(|item| !path.starts_with(&format!("crates/{}/", item.package)) && word(&item.package.replace('-', "_")) && word(&item.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::edit;

    fn names(path: &str, old: &str, new: &str) -> Vec<String> {
        shared(&Change { files: vec![edit(path, Some(old), Some(new))] }).into_iter().map(|item| item.name).collect()
    }

    #[test]
    fn changed_public_constants_and_refined_functions_are_shared() {
        assert_eq!(names("crates/a/src/tlb.rs", "pub const TLB_SLOTS: u32 = 4096;\n", "pub const TLB_SLOTS: u32 = 8192;\n"), ["TLB_SLOTS"]);
        let refined = "#[flux_rs::sig(fn() -> u32{v: v < 4})]\n#[must_use]\npub fn slot() -> u32 {\n    0\n}\npub fn other() {}\n";
        assert_eq!(names("crates/a/src/x.rs", "pub fn slot() -> u32 {\n    0\n}\n", refined), ["slot"]);
        for (old, new) in [("pub const A: u32 = 1;\n", "pub const A: u32 = 1;\nfn f() {}\n"), ("", "const B: u32 = 2;\npub(crate) const C: u32 = 3;\npub const fn d() {}\n")] {
            assert_eq!(names("crates/a/src/x.rs", old, new), Vec::<String>::new(), "{new}");
        }
    }

    #[test]
    fn a_file_that_names_the_crate_and_the_item_uses_it() {
        let shared = BTreeSet::from([Shared { package: "sake-guestmem".to_owned(), name: "TLB_SLOTS".to_owned() }]);
        let text = "if count <= sake_guestmem::tlb::TLB_SLOTS {}";
        assert!(uses("crates/sake-mem/src/table.rs", text, &shared));
        assert!(!uses("crates/sake-guestmem/src/tlb.rs", text, &shared));
        assert!(!uses("crates/sake-mem/src/table.rs", "const TLB_SLOTS: u32 = 1;", &shared));
        assert!(!uses("crates/sake-mem/src/table.rs", "sake_guestmem::TLB_SLOTS_MAX", &shared));
    }
}
