//! 実行の状態は一人の持ち主が `&mut` で変える (規則 owned-state)。
//!
//! 実行統括 (`Runtime`)、互換層 (`Windows`)、CPU とその最適化の段は、状態を値で持ち、変えるときは
//! `&mut` を借りる。借りる者は一度に一人なので、別名を通した書き換えも、途中の状態を別の誰かが読むことも、
//! 借用検査が書けなくする (GhostCell のような、別名と書き換えを分ける型を足す必要が無い)。内側の可変性
//! (`Cell`・`RefCell`・錠・原子変数・一度だけの初期化) を持ち込むと、`&` を持つ者が書き換えられるようになり、
//! この保証が型から外れる。スレッドも同じで、この範囲は一つのスレッドで動く (並べて走るのは試験だけで、
//! それは別の `Runtime` の値である)。
//!
//! 範囲: `crates/sake/src/`、`crates/sake-cpu/src/`、`crates/sake-ssa/src/` の全てのファイル。標準の
//! `cell`・`sync`・`thread` のモジュールの名前を書くこと (`use std::cell::RefCell;`、`std::sync::Mutex<..>`)
//! を拒む。読むだけの共有 (`Rc<[u8]>`) は書き換えられないので拒まない。今のスレッドを止めるだけの
//! `std::thread::sleep` (実ホストが時計の時刻まで待つ) も、状態を分けないので拒まない。
//!
//! 実行器の受け口 (`sake-node` のスレッドごとの貸し借り、`sake-wasmi` の呼び口が共有する状態) は Wasm の
//! 呼び出しの形に縛られるので範囲の外で、規則 ARCH004 (`architecture.toml` の thread_locals・process_globals)
//! がファイルごとに数を決める。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 一人の持ち主が `&mut` で変える範囲。
const OWNED: [&str; 3] = ["crates/sake/src/", "crates/sake-cpu/src/", "crates/sake-ssa/src/"];

/// 内側の可変性かスレッドを与える、標準のモジュール。
const SHARED: [&str; 3] = ["cell", "sync", "thread"];

/// 今のスレッドを止めるだけで、状態を分けない `thread` の関数 (実ホストが時計を待つ)。
const OWN_THREAD: [&str; 2] = ["sleep", "yield_now"];

/// 名前の並びが、標準の内側の可変性かスレッドのモジュールを指すか (`std::cell::..`、`core::sync::atomic`、
/// `std::thread::spawn`)。今のスレッドを止めるだけの `std::thread::sleep` は指さない。
fn shared(segments: &[String]) -> bool {
    let [root, module, rest @ ..] = segments else { return false };
    if !["std", "core", "alloc"].contains(&root.as_str()) || !SHARED.contains(&module.as_str()) {
        return false;
    }
    module != "thread" || !matches!(rest, [only] if OWN_THREAD.contains(&only.as_str()))
}

/// 一つのファイルの、名前の並び (道と `use`) を歩く。
struct Find<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl Find<'_> {
    fn add(&mut self, line: usize, shown: &str) {
        self.report.add(
            self.path,
            line,
            format!("`{shown}` は内側の可変性かスレッドを持ち込む。実行の状態は一人の持ち主が `&mut` で変える (別名を通した書き換えと途中の状態の読み出しを借用検査が書けなくする)"),
        );
    }

    /// `use` の木を葉まで歩き、葉ごとの名前の並びを確かめる。
    fn tree(&mut self, prefix: &mut Vec<String>, tree: &syn::UseTree) {
        match tree {
            syn::UseTree::Path(node) => {
                prefix.push(node.ident.to_string());
                self.tree(prefix, &node.tree);
                prefix.pop();
            }
            syn::UseTree::Name(node) => self.leaf(prefix, &node.ident),
            syn::UseTree::Rename(node) => self.leaf(prefix, &node.ident),
            syn::UseTree::Glob(node) => {
                if shared(prefix) {
                    self.add(syn::spanned::Spanned::span(node).start().line, &format!("{}::*", prefix.join("::")));
                }
            }
            syn::UseTree::Group(node) => {
                for item in &node.items {
                    self.tree(prefix, item);
                }
            }
        }
    }

    fn leaf(&mut self, prefix: &[String], ident: &syn::Ident) {
        let mut whole = prefix.to_vec();
        whole.push(ident.to_string());
        if shared(&whole) {
            self.add(ident.span().start().line, &whole.join("::"));
        }
    }
}

impl<'ast> Visit<'ast> for Find<'_> {
    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        self.tree(&mut Vec::new(), &node.tree);
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        let segments: Vec<String> = node.segments.iter().map(|segment| segment.ident.to_string()).collect();
        if shared(&segments) {
            self.add(syn::spanned::Spanned::span(node).start().line, &segments.join("::"));
        }
        syn::visit::visit_path(self, node);
    }
}

/// 設計の原則を書いた文書。
const PRINCIPLES_DOC: &str = "docs/architecture.md";
/// 原則の見出し。
const PRINCIPLE: &str = "## 不正な操作を記述できない API\n";

/// 範囲の中で、標準の内側の可変性とスレッドを使わない。原則を文書に書いておく。
pub fn owned_state(repo: &Repo, report: &mut Report) {
    if !repo.text(PRINCIPLES_DOC).replace("\r\n", "\n").contains(PRINCIPLE) {
        report.add(PRINCIPLES_DOC, 1, "設計の原則「不正な操作を記述できない API」(誤った使い方を書けない形にし、その形を lint で守る) が無い");
    }
    for prefix in OWNED {
        for (path, text) in repo.under(prefix, ".rs") {
            match report.parsed(text) {
                Ok(file) => Find { path, report }.visit_file(&file),
                Err(error) => report.add(path, error.span().start().line, format!("構文木に読めない: {error}")),
            }
        }
    }
}

/// 自己試験: 互換層が `RefCell` で状態を共有する。
fn ref_cell(repo: &mut Repo) {
    repo.append("crates/sake/src/win/env/mod.rs", "\nuse core::cell::RefCell;\n");
}

/// 自己試験: 実行統括が錠を道の形で書く。
fn mutex_path(repo: &mut Repo) {
    repo.append("crates/sake/src/run.rs", "\npub(crate) fn guarded() -> std::sync::Mutex<u8> {\n    std::sync::Mutex::new(0)\n}\n");
}

/// 自己試験: CPU が原子変数を群で取り込む。
fn atomic_group(repo: &mut Repo) {
    repo.append("crates/sake-cpu/src/lib.rs", "\nuse core::sync::{atomic::{AtomicU32, Ordering}};\n");
}

/// 自己試験: 最適化の段がスレッドを作る。
fn thread_glob(repo: &mut Repo) {
    repo.append("crates/sake-ssa/src/lib.rs", "\nuse std::thread::*;\n");
}

/// 自己試験: 互換層が道の形でスレッドを作る (`sleep` と同じ `thread` の下でも、スレッドを分ける関数は拒む)。
fn thread_spawn(repo: &mut Repo) {
    repo.append("crates/sake/src/win/env/mod.rs", "\npub(crate) fn split() {\n    let _ = std::thread::spawn(|| ());\n}\n");
}

/// 自己試験: 原則を文書から外す。
fn principle_dropped(repo: &mut Repo) {
    repo.edit(PRINCIPLES_DOC, |text| text.replacen(PRINCIPLE, "## 使い方\n", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "owned-state",
    kind: crate::Kind::Structure,
    about: "実行統括・互換層・CPU・最適化の段は、状態を一人の持ち主が &mut で変える。標準の cell・sync・thread (内側の可変性、錠、原子変数、スレッド) を使わない (別名を通した書き換えと途中の状態の読み出しを借用検査が書けなくする)",
    check: owned_state,
    breaks: &[ref_cell, mutex_path, atomic_group, thread_glob, thread_spawn, principle_dropped],
};
