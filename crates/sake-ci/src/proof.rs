//! 変更に関わる証明の選び方: Rust の証明 (`crates/*/src/**/proofs.rs`、Kani) と、ゲストの C の証明 (`guest/crt/proofs/*.c`、Kani に同梱の CBMC)。
//!
//! Rust の証明は、変えた関数か、それを呼ぶ同じ crate の関数の名前を書いてあるものを選ぶ。もっと間接に通る証明は、毎朝の全件が確かめる。

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::callers::Callers;
use crate::change::Change;
use crate::code::{functions, in_name, module, touched};
use crate::pick::{Choice, sample};
use crate::repo::{Repo, ends, including};
use crate::variant;

/// Rust の一つの証明。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Proof {
    /// crate の名前。
    pub package: String,
    /// 完全な名前 (`draw::proofs::rop2`)。
    pub name: String,
}

/// C の一つの証明。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CProof {
    /// ファイル。
    pub path: String,
    /// 関数の名前。
    pub name: String,
    /// 回る回数の上限。
    pub unwind: usize,
}

/// 証明と、その本文の語と、書いてあるファイルの道と、そのファイルのコメントでない行の語。変えた関数の一つごとに全ての証明へ問うので、語に分けるのは一度だけにする。
struct Written<'a> {
    proof: Proof,
    body: BTreeSet<&'a str>,
    path: &'a str,
    code: Rc<BTreeSet<&'a str>>,
}

/// `text` の語。
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !in_name(c))
}

/// `text` のコメントでない行の語。crate 名は `use name as alias` や空白・改行を挟むパスにも現れる。
/// `名前::` の形だけに絞ると直接使う crate の証明も落とすので、行頭のコメントだけを除き、他の語は保守的に残す。
fn code_words(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim_start().starts_with("//")).flat_map(words)
}

/// Rust の全ての証明。
fn written(repo: &Repo) -> Vec<Written<'_>> {
    let mut found = Vec::new();
    for (path, file) in repo.under("crates/", "/proofs.rs") {
        let Some((package, module)) = module(path) else { continue };
        let lines: Vec<&str> = file.lines().collect();
        let used = Rc::new(code_words(file).collect());
        found.extend(functions(file).into_iter().filter(|function| function.marks.contains(&"#[kani::proof]")).map(|function| Written {
            proof: Proof { package: package.to_owned(), name: format!("{module}::{}", function.name) },
            body: lines.iter().take(*function.lines.end()).skip(function.lines.start().saturating_sub(1)).flat_map(|line| words(line)).collect(),
            path,
            code: Rc::clone(&used),
        }));
    }
    found
}

/// Rust の全ての証明の名前。
#[must_use]
pub fn proofs(repo: &Repo) -> BTreeSet<Proof> {
    written(repo).into_iter().map(|written| written.proof).collect()
}

/// 変更 `change` で解く Rust の証明。
#[must_use]
pub fn select(change: &Change, repo: &Repo, sources: &BTreeMap<String, String>) -> Choice<BTreeSet<Proof>> {
    if change.touches(&["rust-toolchain.toml", ".github/actions/kani/"]) {
        return Choice::All;
    }
    let all = written(repo);
    let pick = |wanted: &dyn Fn(&Written<'_>) -> bool| all.iter().filter(|proof| wanted(proof)).map(|proof| proof.proof.clone()).collect::<BTreeSet<_>>();
    let mut chosen = BTreeSet::new();
    let mut groups = Vec::new();
    let mut callers = Callers::new(sources);
    for file in change.files.iter().filter(|file| ends(&file.path, &["rs"])) {
        let Some((package, _)) = module(&file.path) else { continue };
        let touched = touched(file);
        if file.path.ends_with("/proofs.rs") {
            for name in &touched.functions {
                let own = pick(&|written| written.path == file.path && written.proof.name.rsplit("::").next() == Some(name));
                if own.is_empty() {
                    groups.push(pick(&|written| written.path == file.path && written.body.contains(name.as_str())));
                }
                chosen.extend(own);
            }
            if touched.outside {
                groups.push(pick(&|written| written.path == file.path));
            }
            continue;
        }
        // 扱わない使い方の列挙 (`cases!`) に変種を足すと、それを全て並べて match する証明がコンパイルできなくなる。関数は変わらないので、
        // その crate の証明を選んでコンパイルする (PR 1585 は main の証明を壊したまま緑だった)。
        if file.new.as_deref().is_some_and(|text| text.contains("cases!")) {
            groups.push(pick(&|written| written.proof.package == package));
        }
        let imported = package.replace('-', "_");
        let naming = |name: &str| pick(&|written| (written.proof.package == package || written.code.contains(imported.as_str())) && written.body.contains(name));
        groups.extend(touched.functions.iter().map(|name| naming(name)));
        // 呼ぶ側の証明は、変えた関数ごとに一つの組にする (組ごとの標本の数で、足す時間に上限がある)。
        for name in &touched.functions {
            let above = callers.of(package, name);
            groups.push(pick(&|written| written.proof.package == package && above.iter().any(|caller| written.body.contains(caller))));
        }
        // 変種を足したら、そのファイルの型を使う証明を選ぶ。
        if variant::added(file) {
            groups.extend(file.new.as_deref().into_iter().flat_map(variant::declared).map(naming));
        }
        if touched.outside {
            let stem = file.path.trim_end_matches(".rs").trim_end_matches("/mod").trim_end_matches("/lib");
            groups.push(pick(&|written| written.path.strip_suffix("/proofs.rs") == Some(stem)));
        }
    }
    sample(groups, &mut chosen, |proof| &proof.package, |_| 0);
    Choice::Some(chosen)
}

/// C の証明の印: 次の行の `void 名前(void) {` が証明の関数。
const MARK: &str = "/* cbmc::proof unwind(";

/// C の全ての証明。
///
/// # Errors
///
/// 印の形か、次の行が証明の関数でない。
pub fn c_proofs(repo: &Repo) -> Result<Vec<CProof>, String> {
    let mut found = Vec::new();
    for (path, text) in repo.under("guest/crt/proofs/", ".c") {
        for (at, (mark, head)) in (1_usize..).zip(text.lines().zip(text.lines().skip(1))).filter(|(_, (mark, _))| mark.starts_with(MARK)) {
            let unwind = mark.strip_prefix(MARK).and_then(|rest| rest.strip_suffix(") */")).and_then(|bound| bound.parse().ok());
            let name = head.strip_prefix("void ").and_then(|rest| rest.strip_suffix("(void) {"));
            let (Some(unwind), Some(name)) = (unwind, name) else { return Err(format!("{path}:{at}: `{MARK}数) */` と `void 名前(void) {{` の二行でない")) };
            found.push(CProof { path: path.to_owned(), name: name.to_owned(), unwind });
        }
    }
    Ok(found)
}

/// 変更 `change` で解く C の証明: 変えたソースを取り込むファイルのもの。
///
/// # Errors
///
/// 印の形か、次の行が証明の関数でない。
pub fn select_c(change: &Change, repo: &Repo) -> Result<Vec<CProof>, String> {
    let sources: Vec<(&str, &str)> = repo.under("guest/", "").collect();
    let reached = including(&sources, &change.paths().map(str::to_owned).collect());
    let mut found = c_proofs(repo)?;
    found.retain(|proof| reached.contains(proof.path.as_str()));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::edit;
    use crate::repo::repo;

    const MENU: &str = "#[kani::proof]\n#[kani::unwind(3)]\nfn menu_holds() {\n    assert!(draw(any()) > 0);\n}\n\n#[kani::proof]\nfn other_holds() {\n    help();\n}\n\nfn help() {\n    1;\n}\n";
    const FAR: &str = "use sake_num::bits;\n#[kani::proof]\nfn far_holds() {\n    bits(draw);\n}\n";

    #[test]
    fn a_comment_naming_a_crate_is_not_a_use_of_it() {
        let text = "//! sake::menu と同じ。\n// sake::draw\nuse sake_num::bits;\n/// sake の texture は sake-gl の試験が見る。\nfn f() { crate::a::b(); }";
        let actual = code_words(text).collect::<BTreeSet<_>>();
        assert!(actual.contains("sake_num"));
        assert!(actual.contains("crate"));
        assert!(actual.contains("a"));
        assert!(!actual.contains("sake"));
        assert!(!actual.contains("menu"));
        assert!(!actual.contains("draw"));
        // Code tokens in an unusual syntactic context stay conservative.
        assert!(code_words("fn f() { crate::a::b(\"sake\"); }").any(|word| word == "sake"));
    }

    #[test]
    fn direct_cross_crate_import_forms_select_the_proof() {
        let change = Change { files: vec![edit("crates/sake-num/src/lib.rs", Some("fn bits() {\n    1;\n}\n"), Some("fn bits() {\n    2;\n}\n"))] };
        for (import, call) in [
            ("use sake_num::bits;", "bits()"),
            ("use sake_num as num;", "num::bits()"),
            ("use sake_num :: bits;", "bits()"),
            ("use sake_num\n    ::bits;", "bits()"),
            ("use {sake_num as num};", "num::bits()"),
        ] {
            let proof = format!("{import}\n#[kani::proof]\nfn far_holds() {{\n    {call};\n}}\n");
            let repo = repo(&[("crates/sake-far/src/proofs.rs", &proof)]);
            assert!(matches!(select(&change, &repo, &BTreeMap::new()), Choice::Some(proofs) if proofs == BTreeSet::from([Proof { package: "sake-far".to_owned(), name: "proofs::far_holds".to_owned() }])), "{import}");
        }
        let commented = "// sake_num::bits;\n#[kani::proof]\nfn far_holds() {\n    bits();\n}\n";
        let repo = repo(&[("crates/sake-far/src/proofs.rs", commented)]);
        assert!(matches!(select(&change, &repo, &BTreeMap::new()), Choice::Some(proofs) if proofs.is_empty()));
    }

    fn sources() -> Repo {
        repo(&[
            ("crates/sake/src/win/menu/proofs.rs", MENU),
            ("crates/sake-far/src/proofs.rs", FAR),
            ("guest/crt/pool.c", ""),
            ("guest/crt/proofs/pool.c", "#include \"../pool.c\"\n/* cbmc::proof unwind(9) */\nvoid pool_holds(void) {\n}\n"),
            ("guest/crt/proofs/lane.c", "/* cbmc::proof unwind(2) */\nvoid lane_holds(void) {\n}\n"),
        ])
    }

    fn picked(path: &str, old: &str, new: &str) -> String {
        match select(&Change { files: vec![edit(path, Some(old), Some(new))] }, &sources(), &BTreeMap::new()) {
            Choice::All => "ALL".to_owned(),
            Choice::Some(proofs) => proofs.iter().map(|proof| format!("{} {}", proof.package, proof.name)).collect::<Vec<_>>().join(", "),
        }
    }

    #[test]
    fn a_changed_function_selects_the_proofs_that_name_it() {
        let menu = "sake win::menu::proofs::menu_holds";
        assert_eq!(picked("crates/sake/src/win/menu.rs", "fn draw() {\n    1;\n}\n", "fn draw() {\n    2;\n}\n"), menu);
        assert_eq!(picked("crates/sake/src/win/other.rs", "fn unknown() {\n    1;\n}\n", "fn unknown() {\n    2;\n}\n"), "");
        // 他の crate の証明は、その crate を使うものだけ。
        assert_eq!(picked("crates/sake-num/src/lib.rs", "fn bits() {\n    1;\n}\n", "fn bits() {\n    2;\n}\n"), "sake-far proofs::far_holds");
        // 表を変えたら、すぐ下の証明。
        assert_eq!(picked("crates/sake/src/win/menu.rs", "const A: u8 = 1;\n", "const A: u8 = 2;\n"), format!("{menu}, sake win::menu::proofs::other_holds"));
        assert_eq!(picked("rust-toolchain.toml", "a", "b"), "ALL");
    }

    #[test]
    fn a_new_variant_selects_the_proofs_of_the_files_types() {
        let repo = repo(&[("crates/sake-far/src/proofs.rs", "#[kani::proof]\nfn env_holds() {\n    Env::START;\n}\n")]);
        let old = "gl_enum! {\n    Blend {\n        Decal = 1,\n    }\n}\npub struct Env {\n    mode: Blend,\n}\n";
        let new = old.replace("Decal = 1,\n", "Decal = 1,\n        Add = 2,\n");
        let change = Change { files: vec![edit("crates/sake-far/src/blend.rs", Some(old), Some(&new))] };
        assert!(matches!(select(&change, &repo, &BTreeMap::new()), Choice::Some(proofs) if proofs.iter().any(|proof| proof.name == "proofs::env_holds")));
    }

    #[test]
    fn a_changed_proof_runs() {
        let path = "crates/sake/src/win/menu/proofs.rs";
        assert_eq!(picked(path, &MENU.replace("> 0", "> 1"), MENU), "sake win::menu::proofs::menu_holds");
        assert_eq!(picked(path, &MENU.replace("    1;", "    2;"), MENU), "sake win::menu::proofs::other_holds");
    }

    #[test]
    fn a_new_case_of_an_enumeration_compiles_the_crates_proofs() {
        let old = "sake::cases! {\n    MenuCase {\n        Lost = \"a\",\n    }\n}\n";
        let new = old.replace("    }\n}", "        Gone = \"b\",\n    }\n}");
        assert_eq!(picked("crates/sake-far/src/cases.rs", old, &new), "sake-far proofs::far_holds");
    }

    #[test]
    fn a_c_proof_runs_when_a_source_it_includes_changed() {
        let picked = |path: &str| select_c(&Change { files: vec![edit(path, Some("a"), Some("b"))] }, &sources()).map(|proofs| proofs.into_iter().map(|proof| (proof.name, proof.unwind)).collect::<Vec<_>>());
        assert_eq!(picked("guest/crt/pool.c"), Ok(vec![("pool_holds".to_owned(), 9)]));
        assert_eq!(picked("guest/crt/proofs/lane.c"), Ok(vec![("lane_holds".to_owned(), 2)]));
        assert_eq!(picked("guest/alpha.c"), Ok(vec![]));
        assert!(c_proofs(&repo(&[("guest/crt/proofs/a.c", "/* cbmc::proof unwind(2) */\nint a;\n")])).is_err());
    }
}
