//! 証明の一覧 (docs/proofs.tsv: 名前、展開の上限、範囲) と、ソースの証明が一致する。
//!
//! 証明は cfg(kani) の中にあり、ふつうのビルドでは宣言の漏れも二重の宣言も見えない。

use std::collections::BTreeMap;

use crate::{Repo, Report};

/// 一覧。
const PROOFS: &str = "docs/proofs.tsv";

/// ソースの一つの証明。
struct Proof<'a> {
    path: &'a str,
    line: usize,
    /// 展開の上限 (`#[kani::unwind(N)]`)。C の証明は一覧だけが持つ。
    unwind: Option<&'a str>,
    rust: bool,
}

/// Rust の証明 (`#[kani::proof]` の後の fn)。
fn rust_proofs<'a>(path: &'a str, text: &'a str, found: &mut Vec<(&'a str, Proof<'a>)>) {
    let (mut marked, mut unwind) = (false, None);
    for (line, content) in crate::numbered(text) {
        let content = content.trim();
        if content == "#[kani::proof]" {
            (marked, unwind) = (true, None);
        } else if let Some(bound) = content.strip_prefix("#[kani::unwind(").and_then(|rest| rest.strip_suffix(")]")) {
            unwind = Some(bound);
        } else if marked && let Some(name) = content.strip_prefix("fn ").and_then(|rest| rest.split('(').next()) {
            found.push((name, Proof { path, line, unwind, rust: true }));
            marked = false;
        }
    }
}

/// ゲストの C の証明 (`/* cbmc::proof */` の次の行の `void 名前(void) {`)。
fn c_proofs<'a>(path: &'a str, text: &'a str, found: &mut Vec<(&'a str, Proof<'a>)>, report: &mut Report) {
    for ((_, mark), (line, head)) in crate::numbered(text).zip(crate::numbered(text).skip(1)) {
        if mark == "/* cbmc::proof */" {
            match head.strip_prefix("void ").and_then(|rest| rest.strip_suffix("(void) {")) {
                Some(name) => found.push((name, Proof { path, line, unwind: None, rust: false })),
                None => report.add(path, line, "cbmc::proof の次の行が `void 名前(void) {` でない"),
            }
        }
    }
}

/// どの証明のファイルも、親のモジュールがちょうど一度宣言する。
fn declared(repo: &Repo, path: &str, report: &mut Report) {
    let folder = path.trim_end_matches("/proofs.rs");
    let parents = [format!("{folder}.rs"), format!("{folder}/mod.rs"), format!("{folder}/lib.rs"), format!("{folder}/main.rs")];
    let count = parents.iter().flat_map(|parent| repo.text(parent).lines()).filter(|line| *line == "mod proofs;" || line.starts_with("pub(") && line.ends_with(") mod proofs;")).count();
    if count != 1 {
        report.add(path, 1, format!("`mod proofs;` の宣言が {count} 個ある (一つでなければ Kani が確かめないか、ビルドが通らない)"));
    }
}

/// ソースの証明と一覧が一対一で、Rust の証明は一覧と同じ展開の上限を持つ。
pub(crate) fn listed(repo: &Repo, report: &mut Report) {
    let mut found = Vec::new();
    for (path, text) in repo.under("crates/", "/proofs.rs") {
        rust_proofs(path, text, &mut found);
        declared(repo, path, report);
    }
    for (path, text) in repo.under("guest/crt/proofs/", ".c") {
        c_proofs(path, text, &mut found, report);
    }
    let mut proofs = BTreeMap::new();
    for (name, proof) in found {
        let (path, line) = (proof.path, proof.line);
        if proofs.insert(name, proof).is_some() {
            report.add(path, line, format!("証明の名前 {name} が二つある"));
        }
    }
    let mut rows = BTreeMap::new();
    for (line, row) in crate::numbered(repo.text(PROOFS)).filter(|(_, row)| !row.starts_with('#') && !row.is_empty()) {
        let mut columns = row.split('\t');
        let (name, bound) = (columns.next().unwrap_or(""), columns.next().unwrap_or(""));
        if rows.insert(name, bound).is_some() {
            report.add(PROOFS, line, format!("証明 {name} の行が二つある"));
        }
        if !proofs.contains_key(name) {
            report.add(PROOFS, line, format!("{name} という証明は無い"));
        }
    }
    for (name, proof) in &proofs {
        match rows.get(name) {
            None => report.add(proof.path, proof.line, format!("証明 {name} が {PROOFS} に無い")),
            Some(bound) if proof.rust && proof.unwind != Some(*bound) => report.add(proof.path, proof.line, format!("証明 {name} に #[kani::unwind({bound})] が無い")),
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    const PROOF: &str = "#[kani::proof]\n#[kani::unwind(3)]\nfn holds() {}\n";
    const C: &str = "/* cbmc::proof */\nvoid c_holds(void) {\n}\n";

    fn check(proof: &str, c: &str, parent: &str, rows: &str) -> usize {
        found("proofs-listed", &[("crates/a/src/x/proofs.rs", proof), ("guest/crt/proofs/k.c", c), ("crates/a/src/x.rs", parent), ("docs/proofs.tsv", rows)]).len()
    }

    #[test]
    fn proofs_and_their_list_agree() {
        let rows = "# 見出し\nc_holds\t2\t-\nholds\t3\t-\n";
        assert_eq!(check(PROOF, C, "mod proofs;\n", rows), 0);
        assert_eq!(check(PROOF, C, "pub(super) mod proofs;\n", rows), 0);
        assert_eq!(check(PROOF, C, "", rows), 1, "宣言が無い");
        assert_eq!(check(PROOF, C, "mod proofs;\nmod proofs;\n", rows), 1, "二重の宣言");
        assert_eq!(check(&PROOF.replace('3', "4"), C, "mod proofs;\n", rows), 1, "展開の上限が違う");
        assert_eq!(check(&PROOF.replace("holds", "other"), C, "mod proofs;\n", rows), 2, "一覧に無い証明と、証明の無い行");
        assert_eq!(check(PROOF, &C.replace("(void) {", "(int a) {"), "mod proofs;\n", rows), 2, "C の証明の形が違う");
        assert_eq!(check(PROOF, C, "mod proofs;\n", &format!("{rows}holds\t3\t-\n")), 1, "二つの行");
        assert_eq!(check(&PROOF.repeat(2), C, "mod proofs;\n", rows), 1, "同じ名前の証明");
    }
}
