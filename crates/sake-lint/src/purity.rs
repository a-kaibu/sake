//! 計算を純粋な crate に置き、性質の試験か証明で守る (docs/conventions.md の「DLL の計算を切り出す」)。
//!
//! 純粋な crate は `sake` に依存しないので、`Ctx` もゲストのメモリも名指せない。そこに置いた計算が状態を読めないことは、
//! crate の境界が保証する。境界で防げないのは、計算をそもそも `sake` に依存する側へ書くことと、純粋な側に置いた計算を
//! 確かめずに済ませること。その二つだけをここで数える。
//!
//! `Ctx` を受け取る関数の数は数えない: API の入り口は `Ctx` を受け取るのが正しく、API を足すたびに増えるので、
//! 計算が混ざっているかどうかを表さない。

use std::collections::BTreeSet;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

use crate::arch::{self, Ceiling, Component};
use crate::syntax::{self, Facts};
use crate::{Repo, Report};

/// ゲストとのやり取りを持つ crate。
const SHELL: &str = "sake";

/// 配る crate を、`sake` に (間を挟んででも) 依存するか `sake` 自身であるもの (真) と、純粋なもの (偽) に分けたもの。
fn shipped<'r>(repo: &'r Repo, report: &mut Report) -> Vec<(bool, Component, Vec<(&'r str, &'r Facts)>)> {
    let components = arch::shipped_facts(repo, report);
    let edges: Vec<(String, Vec<String>)> = components.iter().map(|(component, _)| (component.name.clone(), arch::normal_dependencies(repo, component, report))).collect();
    let mut shell = BTreeSet::from([SHELL.to_owned()]);
    loop {
        let before = shell.len();
        shell.extend(edges.iter().filter(|(_, needs)| needs.iter().any(|name| shell.contains(name))).map(|(name, _)| name.clone()).collect::<Vec<_>>());
        if shell.len() == before {
            break;
        }
    }
    components.into_iter().map(|(component, files)| (shell.contains(&component.name), component, files)).collect()
}

/// `sake` に依存する crate の関数は、計算 (算術・ビット演算) をしない。
///
/// まだ切り出していない crate は、表の `calculations` に今の数を上限として持ち、増やせない。
pub(crate) fn calculations(repo: &Repo, report: &mut Report) {
    const HOW: &str = "純粋な crate (sake-X-core か分野の crate) の関数に移し、性質の試験を付けて、ここからは値を渡して呼ぶ";
    for (_, component, files) in shipped(repo, report).into_iter().filter(|(shell, ..)| *shell) {
        let places: Vec<_> =
            files.iter().flat_map(|(path, facts)| facts.calculations.iter().map(move |line| (*path, *line, "ゲストとやり取りする crate の中の計算".to_owned()))).collect();
        Ceiling { key: "calculations", most: component.calculations, what: "ゲストとやり取りする crate の中の計算", how: HOW }.hold(&component, &places, report);
    }
}

/// 純粋な crate の、分岐か計算をする `pub fn` は、性質の試験 (proptest) か証明 (Kani) が名指しする。答えを Flux の篩型で絞ったものは、証明があると数える。
///
/// 名指しは、試験と証明の本体と、そこから呼ぶ試験の側の関数の中で探す。まだ足りない crate は、表の `unproven` に今の数を上限として持つ。
pub(crate) fn unproven(repo: &Repo, report: &mut Report) {
    const HOW: &str = "その crate の試験に、この関数を呼ぶ proptest の性質か Kani の証明を足す (答えを Flux の篩型で絞ってもよい)";
    for (_, component, files) in shipped(repo, report).into_iter().filter(|(shell, ..)| !*shell) {
        let named = named(repo, &component, report);
        let mut places = Vec::new();
        for (path, facts) in files {
            let missing = facts.deciding.iter().filter(|(_, name)| !named.contains(name));
            places.extend(missing.map(|(line, name)| (path, *line, format!("`{name}` を呼ぶ性質の試験も証明も無い"))));
        }
        Ceiling { key: "unproven", most: component.unproven, what: "性質の試験も証明も無い pub fn ", how: HOW }.hold(&component, &places, report);
    }
}

/// `component` の性質の試験と証明が名指しする名前。
fn named(repo: &Repo, component: &Component, report: &mut Report) -> BTreeSet<String> {
    let mut found = Vec::new();
    for (path, text) in repo.under(&component.root(), ".rs") {
        if let Some(stream) = (text.contains("proptest") || text.contains("kani::") || arch::is_test(path)).then(|| syntax::tokens(path, text, report)).flatten() {
            checks(stream, arch::is_test(path), false, &mut found);
        }
    }
    let mut named: BTreeSet<String> = found.iter().filter(|check| check.starts).flat_map(|check| check.names.iter().cloned()).collect();
    loop {
        let before = named.len();
        let helpers = found.iter().filter(|check| check.helper && named.contains(&check.name));
        named.extend(helpers.flat_map(|check| check.names.iter().cloned()).collect::<Vec<_>>());
        if named.len() == before {
            return named;
        }
    }
}

/// 一つの関数と、その本体に出る名前。
struct Check {
    name: String,
    /// 性質の試験か証明か。
    starts: bool,
    /// 試験の側の関数か (性質の試験から呼ばれたら、その中の名前も名指しに数える)。
    helper: bool,
    names: BTreeSet<String>,
}

/// `stream` の関数を集める。`property` は `proptest!` の中か、`helper` は試験の側のファイルか mod の中か。
fn checks(stream: TokenStream, helper: bool, property: bool, out: &mut Vec<Check>) {
    let mut trees = stream.into_iter().peekable();
    // 次の宣言に付いた属性の中の名前 (`#[kani::proof_for_contract(f)]` は `f` も名指しする)。
    let mut attributes = BTreeSet::new();
    let mut macro_name = String::new();
    while let Some(tree) = trees.next() {
        match tree {
            TokenTree::Punct(mark) if mark.as_char() == '#' => {
                if let Some(TokenTree::Group(attribute)) = trees.next_if(|next| matches!(next, TokenTree::Group(group) if group.delimiter() == Delimiter::Bracket)) {
                    names(attribute.stream(), &mut attributes);
                }
            }
            TokenTree::Punct(mark) => {
                if mark.as_char() == ';' {
                    attributes.clear();
                    macro_name.clear();
                }
            }
            TokenTree::Ident(word) if word == "fn" => {
                let Some(TokenTree::Ident(name)) = trees.next() else { continue };
                let mut inside = core::mem::take(&mut attributes);
                let proof = inside.contains("kani") && inside.iter().any(|word| word.starts_with("proof"));
                for part in trees.by_ref() {
                    match part {
                        TokenTree::Group(group) => {
                            names(group.stream(), &mut inside);
                            if group.delimiter() == Delimiter::Brace {
                                break;
                            }
                        }
                        TokenTree::Punct(end) if end.as_char() == ';' => break,
                        TokenTree::Punct(_) | TokenTree::Ident(_) | TokenTree::Literal(_) => {}
                    }
                }
                let runs = ["proptest", "TestRunner"].iter().any(|word| inside.contains(*word));
                out.push(Check { name: name.to_string(), starts: property || proof || runs, helper, names: inside });
            }
            // 試験の側の型の、trait の実装。性質の試験が型を名指しすれば、trait を通して呼ばれる関数の中も名指しに数える。
            TokenTree::Ident(word) if word == "impl" && helper => {
                let mut head = Vec::new();
                while let Some(part) = trees.next_if(|next| !matches!(next, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace)) {
                    head.push(part.to_string());
                }
                if let (Some(at), Some(TokenTree::Group(body))) = (head.iter().position(|part| part == "for"), trees.peek()) {
                    let mut inside = BTreeSet::new();
                    names(body.stream(), &mut inside);
                    out.extend(head.iter().skip(at).nth(1).map(|name| Check { name: name.clone(), starts: false, helper, names: inside }));
                }
            }
            TokenTree::Ident(word) => macro_name = word.to_string(),
            TokenTree::Group(group) => {
                let testing = attributes.contains("cfg") && attributes.contains("test");
                let inside_property = property || macro_name == "proptest";
                checks(group.stream(), helper || testing, inside_property, out);
                if group.delimiter() == Delimiter::Brace {
                    attributes.clear();
                    macro_name.clear();
                }
            }
            TokenTree::Literal(_) => {}
        }
    }
}

/// `stream` に出る名前。
fn names(stream: TokenStream, out: &mut BTreeSet<String>) {
    for tree in stream {
        match tree {
            TokenTree::Ident(name) => {
                out.insert(name.to_string());
            }
            TokenTree::Group(group) => names(group.stream(), out),
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    /// `sake-node` が `sake-a` に、`sake-a` が `sake` と `sake-a-core` に依存するリポジトリで、`rule` が見つけた所。
    fn check(rule: &str, (shell, core): (&str, &str), files: &[(&str, &str)]) -> Vec<String> {
        let empty = ["dependencies", "host_io", "io_paths", "real_time", "thread_locals", "process_globals"].map(|key| format!("{key} = []\n")).concat();
        let row = |name: &str, ceiling: &str| format!("[component.{name}]\nabout = \"a\"\nunsafe = false\n{ceiling}{empty}");
        let table = [row("sake", ""), row("sake-a", shell), row("sake-a-core", core), row("sake-node", "")].concat();
        let mut all = vec![
            ("architecture.toml", table.as_str()),
            ("crates/sake/Cargo.toml", "[package]\n"),
            ("crates/sake-a/Cargo.toml", "[dependencies]\nsake = 1\nsake-a-core = 1\n"),
            ("crates/sake-a-core/Cargo.toml", "[dev-dependencies]\nproptest = 1\n"),
            ("crates/sake-node/Cargo.toml", "[dependencies]\nsake-a = 1\n"),
        ];
        all.extend(files);
        found(rule, &all)
    }

    #[test]
    fn calculations_are_found_only_in_crates_that_reach_the_guest() {
        let at = |crate_name: &str, text: &str| check("shell-calculations", ("", ""), &[(&format!("crates/{crate_name}/src/a.rs"), text)]);
        let bad = [
            "fn f(a: u32, b: u32) -> u32 { a * b }",
            "fn f(a: u32) -> u32 { a & 0xFF }",
            "fn f(a: u32) -> u32 { a >> 3 }",
            "fn f(a: u32, b: u32) -> u32 { a.wrapping_add(b) }",
            "fn f(a: u32) -> u32 { a.saturating_mul(4) }",
            "fn f(a: u32, b: u32) -> u32 { a.div_ceil(b) }",
            "impl A { fn f(&mut self, a: u32) { self.a += a; } }",
            "fn f(a: u32) -> bool { (a >> 3) & 1 != 0 }",
            "fn f(a: &[u32]) { a.iter().map(|b| b ^ a.len()); }",
            "fn f(a: u32, b: u32) -> bool { matches!(a % b, 3) }",
        ];
        for text in bad {
            assert_eq!(at("sake-a", text), ["crates/sake-a/src/a.rs:1"], "{text}");
            assert_eq!(at("sake", text), ["crates/sake/src/a.rs:1"], "{text}");
            assert_eq!(at("sake-a-core", text), [""; 0], "{text}");
        }
        let good = [
            "fn f(at: Va) -> Va { at.wrapping_add(4).wrapping_add(super::HEAD) }",
            "fn f(style: u32) -> bool { style & WS_CHILD == 0 && 0 != style & (A | B) }",
            "fn f() -> u32 { WS_CHILD | WS_VISIBLE }",
            "fn f(a: u32) -> bool { a < 3 || a == 9 }",
            "const A: u32 = 1 << 3; fn f() { const B: u32 = 1 << 4; }",
            "#[cfg(test)]\nmod tests { fn f(a: u32) -> u32 { a * 2 } }",
        ];
        for text in good {
            assert_eq!(at("sake-a", text), [""; 0], "{text}");
        }
        let two = [("crates/sake-a/src/a.rs", "fn f(a: u32) -> u32 { a * a / 3 }")];
        assert_eq!(check("shell-calculations", ("calculations = 1\n", ""), &two).len(), 1);
        assert_eq!(check("shell-calculations", ("calculations = 2\n", ""), &two), [""; 0]);
        assert_eq!(check("shell-calculations", ("calculations = 2\n", ""), &[]).len(), 1);
    }

    #[test]
    fn a_public_calculation_is_named_by_a_property_or_a_proof() {
        const CODE: &str = "pub fn f(a: u32) -> u32 { if a > 3 { 1 } else { a } }";
        let with = |path: &str, text: &str| check("unproven-calculations", ("", ""), &[("crates/sake-a-core/src/a.rs", CODE), (path, text)]);
        let good = [
            ("crates/sake-a-core/src/a/tests.rs", "proptest! { #[test] fn holds(a in 0..9u32) { prop_assert!(f(a) < 9); } }"),
            ("crates/sake-a-core/tests/a.rs", "fn model(a: u32) { f(a); }\nproptest::proptest! { #![x(1)] #[test] fn holds(a in 0..9u32) { model(a); } }"),
            ("crates/sake-a-core/tests/a.rs", "#[test] fn holds() { TestRunner::default().run(&any(), |a| f(a)); }"),
            ("crates/sake-a-core/tests/a.rs", "struct Kind;\nimpl<'a> Load<'a> for Kind { fn load(a: u32) { f(a); } }\nproptest! { fn holds(a in 0..9u32) { read::<Kind>(a); } }"),
            ("crates/sake-a-core/src/proofs.rs", "#[kani::proof]\nfn holds() { f(kani::any()); }"),
            ("crates/sake-a-core/src/proofs.rs", "#[kani::proof_for_contract(f)]\nfn holds() { call(); }"),
            ("crates/sake-a-core/src/b.rs", "#[cfg(test)]\nmod tests { fn model() { f(1); } proptest! { fn holds(a in 0..9u32) { model(); } } }"),
        ];
        for (path, text) in good {
            assert_eq!(with(path, text), [""; 0], "{text}");
        }
        let bad = [
            ("crates/sake-a-core/src/a/tests.rs", "#[test] fn once() { assert_eq!(f(1), 1); }"),
            ("crates/sake-a-core/src/a/tests.rs", "#[test] fn once() { f(1); }\nproptest! { fn holds(a in 0..9u32) { g(a); } }"),
            ("crates/sake-a-core/tests/a.rs", "impl Load for Kind { fn load(a: u32) { f(a); } }\nproptest! { fn holds(a in 0..9u32) { read::<Other>(a); } }"),
            ("crates/sake-a/tests/a.rs", "proptest! { fn holds(a in 0..9u32) { f(a); } }"),
            ("crates/sake-a-core/src/b.rs", "// proptest! { fn holds(a in 0..9u32) { f(a); } }\nfn g() { f(1); }"),
        ];
        for (path, text) in bad {
            assert_eq!(with(path, text), ["crates/sake-a-core/src/a.rs:1"], "{text}");
        }
    }

    #[test]
    fn a_function_that_only_hands_values_on_needs_no_property() {
        let at = |crate_name: &str, text: &str| check("unproven-calculations", ("", ""), &[(&format!("crates/{crate_name}/src/a.rs"), text)]);
        let plain = [
            "pub fn f(&self) -> u32 { self.a }", "pub fn f(a: u32) -> A { A::new(a) }", "fn f(a: u32) -> u32 { a * a }", "pub(crate) fn f(a: u32) -> u32 { a * a }",
            "#[proc_macro_derive(Save, attributes(save))] pub fn f(a: TokenStream) -> TokenStream { match a { _ => a } }",
            "#[flux_rs::sig(fn(a: u32) -> Page[a / 4096])] pub fn f(a: u32) -> Page { Page(a / 4096) }",
            "#[flux_rs::sig(fn(a: u32) -> Option<u32{v: v < a}>)] pub fn f(a: u32) -> Option<u32> { a.checked_sub(1) }",
        ];
        for text in plain {
            assert_eq!(at("sake-a-core", &format!("impl A {{ {text} }}")), [""; 0], "{text}");
        }
        let deciding = [
            "a * b", "a < b", "match a { 1 => 2, _ => b }", "{ for x in a {} 1 }", "a.iter().filter(|x| x.b).count()", "a.wrapping_neg()", "{ let Some(b) = a else { return 1 }; b }", "matches!(a, 1)",
        ];
        for signature in ["fn(a: &mut A)", "fn(a: u32[@n]) -> [u32; 2]", "fn(a: u32{v: v < 9}) -> u32"] {
            let text = format!("#[flux_rs::spec({signature})] pub fn f(a: u32) -> u32 {{ a * a }}");
            assert_eq!(at("sake-a-core", &text), ["crates/sake-a-core/src/a.rs:1"], "{text}");
        }
        for text in deciding {
            let text = format!("pub fn f() -> u32 {{ {text} }}");
            assert_eq!(at("sake-a-core", &text), ["crates/sake-a-core/src/a.rs:1"], "{text}");
            assert_eq!(at("sake-a", &text), [""; 0], "{text}");
        }
        let two = [("crates/sake-a-core/src/a.rs", "pub fn f(a: u32) -> u32 { a * a }\npub fn g(a: u32) -> u32 { a * a }")];
        assert_eq!(check("unproven-calculations", ("", "unproven = 1\n"), &two).len(), 1);
        assert_eq!(check("unproven-calculations", ("", "unproven = 2\n"), &two), [""; 0]);
    }
}
