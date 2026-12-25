//! PeekMessageA の「列が空」の印を、互換層へ入る全ての口とタイマーの期限で消す約束。
//!
//! sake の kernelbase.dll の PeekMessageA (guest/crt/kernelbase.c) は、スレッド環境の印が立っていれば境界を出ずに
//! 0 を返す。互換層は列を空と確かめたときだけ印を立て (crates/sake/src/win/user32/peek.rs)、
//!
//! - 実行統括 (`run.rs`・`run/*.rs`) が環境 (`self.env()`) を渡して呼ぶ互換層の口 (`win.<関数>(..)`、
//!   `&mut env`、`crate::win::..::<関数>(win, ..)`) は、`&self` だけを借りる読み出しを除き、本体の最初で
//!   `quiet_ended(env)?` を呼んで印を消す (口の処理がメッセージを増やしうる)。
//! - `Runtime::slice` は、ゲストを実行する (`self.execute`) 前に `win.clock_reached(..)` で、期限を過ぎた
//!   タイマーのあるスレッドの印を消し、`win.show_clock(..)` で、ゲストの GetTickCount と timeGetTime が読む今の時刻の
//!   値を置く (置かないと、時計を読んで回すゲストの時刻が止まる)。
//!
//! 検出しないもの: 印を消した後に処理がメッセージを増やさないこと自体 (それはゲスト guest/peekquiet.c の
//! golden と、PeekMessageA を使う他のゲストの golden が確かめる)。

use std::collections::{BTreeMap, BTreeSet};

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 実行統括。
const RUN_RS: &str = "crates/sake/src/run.rs";
/// 印を消さなくてよい口と理由。
const EXEMPT: [(&str, &str); 3] = [
    ("refresh", "描いてあるウィンドウの面をホストへの出力に足すだけで、ゲストのメッセージも時刻も変えない"),
    ("release_host", "実行の終わりにホストの資源を返すだけで、その後ゲストを実行しない"),
    ("show_clock", "スレッド環境に時計の値を置くだけで、メッセージを増やさない (期限の来たタイマーは先に clock_reached が見る)"),
];

/// 引数が互換層へ貸す環境 (`&mut self.env()` か、作っておいた `&mut env`) か。
fn lends_env(arg: &syn::Expr) -> bool {
    let text = arg.to_token_stream().to_string();
    text.contains("env ()") || text == "& mut env"
}

/// 実行統括が環境を渡して呼ぶ互換層の口の名前を集める。
struct Calls {
    names: BTreeMap<String, usize>,
    /// `slice` の中で、clock_reached を呼んだ後に execute を呼んだ。
    ordered: bool,
    /// `slice` の中で、show_clock を呼んだ後に execute を呼んだ。
    clocked: bool,
    within: String,
    reached: bool,
    shown: bool,
}

impl<'ast> Visit<'ast> for Calls {
    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        let outer = std::mem::replace(&mut self.within, node.sig.ident.to_string());
        self.reached = false;
        self.shown = false;
        syn::visit::visit_impl_item_fn(self, node);
        self.within = outer;
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let receiver = node.receiver.to_token_stream().to_string();
        let lends_env = node.args.iter().any(lends_env);
        let line = syn::spanned::Spanned::span(&node.method).start().line;
        if receiver == "win" && lends_env {
            self.names.entry(node.method.to_string()).or_insert(line);
            if node.method == "clock_reached" && self.within == "slice" {
                self.reached = true;
            }
            if node.method == "show_clock" && self.within == "slice" {
                self.shown = true;
            }
        }
        if self.within == "slice" && receiver == "self" && node.method == "execute" {
            self.ordered |= self.reached;
            self.clocked |= self.shown;
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        let passes_win = node.args.first().is_some_and(|arg| arg.to_token_stream().to_string() == "win");
        let lends_env = node.args.iter().any(lends_env);
        if passes_win && lends_env && let syn::Expr::Path(path) = &*node.func && let Some(last) = path.path.segments.last() {
            let line = syn::spanned::Spanned::span(&last.ident).start().line;
            self.names.entry(last.ident.to_string()).or_insert(line);
        }
        syn::visit::visit_expr_call(self, node);
    }
}

/// 口の定義を探し、本体の最初の文を確かめる。
struct Definitions<'a> {
    names: &'a BTreeMap<String, usize>,
    /// 今いる impl が `Windows` のもの。
    in_windows: bool,
    path: &'a str,
    found: BTreeSet<String>,
    report: &'a mut Report,
}

impl Definitions<'_> {
    fn check(&mut self, sig: &syn::Signature, block: &syn::Block, receiver: &str) {
        let name = sig.ident.to_string();
        if !self.names.contains_key(&name) || matches!(name.as_str(), "quiet_ended" | "clock_reached") {
            return;
        }
        // `&self` だけを借りる口は互換層の状態を変えない。
        let borrows_only = sig.inputs.first().is_some_and(|input| matches!(input, syn::FnArg::Receiver(receiver) if receiver.mutability.is_none()));
        let has_env = sig.inputs.iter().any(|input| input.to_token_stream().to_string().contains("Env"));
        if !has_env {
            return;
        }
        self.found.insert(name.clone());
        if borrows_only || EXEMPT.iter().any(|(exempt, _)| *exempt == name) {
            return;
        }
        let first = block.stmts.first().map_or_else(String::new, |stmt| stmt.to_token_stream().to_string());
        if first != format!("{receiver} . quiet_ended (env) ? ;") {
            let line = syn::spanned::Spanned::span(&sig.ident).start().line;
            self.report.add(self.path, line, format!("互換層の口 {name} が最初に `{receiver}.quiet_ended(env)?` で PeekMessageA の「列が空」の印を消していない (口の処理がメッセージを増やすと、ゲストの PeekMessageA が古い印で 0 を返す)"));
        }
    }
}

impl<'ast> Visit<'ast> for Definitions<'_> {
    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        let outer = std::mem::replace(&mut self.in_windows, node.trait_.is_none() && node.self_ty.to_token_stream().to_string() == "Windows");
        syn::visit::visit_item_impl(self, node);
        self.in_windows = outer;
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if self.in_windows {
            self.check(&node.sig, &node.block, "self");
        }
        syn::visit::visit_impl_item_fn(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        let takes_win = node.sig.inputs.first().is_some_and(|input| matches!(input, syn::FnArg::Typed(typed) if typed.pat.to_token_stream().to_string() == "win"));
        if takes_win {
            self.check(&node.sig, &node.block, "win");
        }
        syn::visit::visit_item_fn(self, node);
    }
}

/// 実行統括が環境を渡して呼ぶ互換層の口は最初に印を消し、slice は実行の前に期限で印を消す。
pub fn quiet_ended(repo: &Repo, report: &mut Report) {
    let mut calls = Calls { names: BTreeMap::new(), ordered: false, clocked: false, within: String::new(), reached: false, shown: false };
    for (path, text) in repo.under("crates/sake/src/run", ".rs") {
        match report.parsed(text) {
            Ok(file) => calls.visit_file(&file),
            Err(error) => report.add(path, error.span().start().line, format!("構文木に読めない: {error}")),
        }
    }
    if !calls.ordered {
        report.add(RUN_RS, 1, "Runtime::slice がゲストを実行する前に win.clock_reached(..) で期限を過ぎたタイマーのあるスレッドの「列が空」の印を消していない");
    }
    if !calls.clocked {
        report.add(RUN_RS, 1, "Runtime::slice がゲストを実行する前に win.show_clock(..) で今の時刻の GetTickCount と timeGetTime の値を置いていない (時計を読んで回すゲストの時刻が止まる)");
    }
    let mut found = BTreeSet::new();
    for (path, text) in repo.under("crates/sake/src/win/", ".rs") {
        if let Ok(file) = report.parsed(text) {
            let mut definitions = Definitions { names: &calls.names, in_windows: false, path, found: BTreeSet::new(), report };
            definitions.visit_file(&file);
            found.extend(definitions.found);
        }
    }
    for (name, line) in &calls.names {
        if !found.contains(name) && !matches!(name.as_str(), "quiet_ended" | "clock_reached" | "start") {
            report.add(RUN_RS, *line, format!("互換層の口 {name} の定義 (環境を受け取る関数) が crates/sake/src/win/ に見つからない (印を消すかを確かめられない)"));
        }
    }
}

/// 自己試験: API の入口で印を消さない。
pub(crate) fn gate_keeps_quiet(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/calls.rs", |text| text.replacen("    pub fn gate(&mut self, env: &mut Env<'_>, thread: ThreadId, addr: u32) -> Result<(), End> {\n        self.quiet_ended(env)?;\n", "    pub fn gate(&mut self, env: &mut Env<'_>, thread: ThreadId, addr: u32) -> Result<(), End> {\n", 1));
}

/// 自己試験: 入力を入れる口で印を消さない。
pub(crate) fn input_keeps_quiet(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/input/mod.rs", |text| text.replacen("    win.quiet_ended(env)?;\n", "", 1));
}

/// 自己試験: 実行の前に期限で印を消さない。
pub(crate) fn clock_ignored(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replacen("        win.clock_reached(&mut self.env())?;\n", "", 1));
}

/// 自己試験: 実行の前に時計の値を置かない。
pub(crate) fn clock_hidden(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replacen("        win.show_clock(&mut self.env(), thread)?;\n", "", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "quiet-ended",
    kind: crate::Kind::Structure,
    about: "PeekMessageA の「列が空」の印 (スレッド環境、ゲストの kernelbase.dll が読む) を、実行統括が呼ぶ互換層の全ての口が最初に消し、Runtime::slice がゲストの実行の前に期限を過ぎたタイマーで消す (印のある間の答え 0 が互換層の答えと同じ)。slice は実行の前に、ゲストの GetTickCount と timeGetTime が読む時計の値も置く",
    check: quiet_ended,
    breaks: &[gate_keeps_quiet, input_keeps_quiet, clock_ignored, clock_hidden],
};
