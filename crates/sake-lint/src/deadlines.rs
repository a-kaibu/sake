//! 期限を処理し終えてから互換層を呼ぶ約束 (レビュー ada52fb7 §1 P1)。
//!
//! kome の advance は一度に処理する期限の数に目安を持ち、残れば `more` を返す。その途中で互換層
//! (サービスの呼び出し・I/O の完了・入力) を呼ぶと、目安の大きさでゲストの結果が変わる。
//!
//! - kome の時刻を進める権利 (`kome::Timekeeper`。kome の `Kernel::advance` は権利の持ち主しか呼べない) は
//!   実行統括 (`run.rs`) だけが持ち、互換層へ貸す環境には渡さない。権利で `advance` を呼ぶのは
//!   `Runtime::advance` だけで、その中で `more` が偽になるまで繰り返す (途中の状態を外へ出さない)。
//! - 互換層へ渡す I/O の完了と入力 (`collect`・`inputs`) は、ホストの時計ではなく kome の時刻 (期限を
//!   処理し終えた時刻) で区切る。
//!
//! 検出しないもの: 結果が目安によらないこと自体 (それは試験 `sake::deadlines` が、目安を 1 から既定まで
//! 変えて確かめる)。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 実行統括と、その I/O の部分。
const RUN_RS: &str = "crates/sake/src/run.rs";
const IO_RS: &str = "crates/sake/src/run/io.rs";

/// 関数ごとに、kome の advance とホストの時計の読み出しを集める。
struct Advances<'a> {
    path: &'a str,
    /// 今いる関数の名前。
    within: String,
    /// `Runtime::advance` が `more` の偽まで繰り返している。
    loops: bool,
    report: &'a mut Report,
}

impl Advances<'_> {
    fn enter(&mut self, sig: &syn::Signature, block: &syn::Block) {
        let name = &sig.ident;
        let outer = std::mem::replace(&mut self.within, name.to_string());
        // 引数と戻り値の型も見る (権利を受け取る・返す関数)。
        self.visit_signature(sig);
        if self.path == RUN_RS && name == "advance" {
            let body = block.to_token_stream().to_string();
            // 時計を読む前に、読んだときの命令の数を覚えてよい (Runtime::advance_when_due が読む間隔を決める)。
            let body = body.replacen("{ self . clock_steps = self . steps ; ", "{ ", 1);
            self.loops = body.starts_with("{ let now = self . host . now () ; loop {") && body.contains("if ! advanced ? . more () { return Ok (()) ; }");
        }
        self.visit_block(block);
        self.within = outer;
    }
}

impl<'ast> Visit<'ast> for Advances<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.enter(&node.sig, &node.block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.enter(&node.sig, &node.block);
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        // 時刻を進める権利は実行統括だけが持つ。他のファイルが型の名前を書けば、権利を受け取るか持てる。
        if self.path != RUN_RS && node.segments.last().is_some_and(|last| last.ident == "Timekeeper") {
            let line = syn::spanned::Spanned::span(node).start().line;
            self.report.add(self.path, line, "kome の時刻を進める権利 (Timekeeper) を実行統括の外で扱っている (互換層は時刻を進めない。Runtime::advance だけが期限を処理し終えるまで進める)");
        }
        syn::visit::visit_path(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let receiver = node.receiver.to_token_stream().to_string();
        let line = syn::spanned::Spanned::span(&node.method).start().line;
        if node.method == "advance" && (receiver == "self . keeper" || receiver.ends_with("keeper")) && !(self.path == RUN_RS && self.within == "advance") {
            self.report.add(self.path, line, format!("kome の advance を {} で呼んでいる (Runtime::advance だけが、期限を処理し終えるまで呼ぶ)", self.within));
        }
        if node.method == "now" && receiver == "self . host" && matches!(self.within.as_str(), "collect" | "inputs") {
            self.report.add(self.path, line, format!("{} がホストの時計で区切っている (kome の時刻で区切る。期限を処理し終えた時刻より先の完了・入力を渡さない)", self.within));
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// kome の advance は Runtime::advance だけが期限を処理し終えるまで呼び、完了と入力は kome の時刻で区切る。
pub fn deadlines_caught_up(repo: &Repo, report: &mut Report) {
    let mut loops = false;
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        match report.parsed(text) {
            Ok(file) => {
                let mut find = Advances { path, within: String::new(), loops: false, report };
                find.visit_file(&file);
                loops |= find.loops;
            }
            Err(error) => report.add(path, error.span().start().line, format!("構文木に読めない: {error}")),
        }
    }
    if !loops {
        report.add(RUN_RS, 1, "Runtime::advance が kome の advance を more が偽になるまで繰り返していない (途中の状態で互換層を呼ぶ)");
    }
}

/// 自己試験: 一度だけ advance を呼び、残ったかを覚える (直す前の形)。
pub(crate) fn single_batch(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replacen("            if !advanced?.more() {\n                return Ok(());\n            }\n", "            let _more = advanced?.more();\n            return Ok(());\n", 1));
}

/// 自己試験: pump が自分で kome の advance を呼ぶ。
pub(crate) fn advance_elsewhere(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replacen("            if self.kernel.pending_effects() > 0 {\n", "            let _ = self.keeper.advance(&mut self.kernel, self.host.now());\n            if self.kernel.pending_effects() > 0 {\n", 1));
}

/// 自己試験: 互換層へ貸す環境に、時刻を進める権利を渡す。
pub(crate) fn keeper_lent(repo: &mut Repo) {
    repo.append("crates/sake/src/win/env/mod.rs", "\npub(crate) fn lend(keeper: &mut kome::Timekeeper) -> &mut kome::Timekeeper {\n    keeper\n}\n");
}

/// 自己試験: 完了をホストの時計で区切る。
pub(crate) fn completions_by_host_clock(repo: &mut Repo) {
    repo.edit(IO_RS, |text| text.replacen("        let now = self.kernel.now();\n        while let Some(finished) = self.host.poll(now) {", "        let now = self.host.now();\n        while let Some(finished) = self.host.poll(now) {", 1));
}

/// 自己試験: 入力をホストの時計で区切る。
pub(crate) fn inputs_by_host_clock(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replacen("        let now = self.kernel.now();\n        while let Some(event) = self.host.input(now) {", "        let now = self.host.now();\n        while let Some(event) = self.host.input(now) {", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "deadlines-caught-up",
    kind: crate::Kind::Structure,
    about: "kome の時刻を進める権利 (Timekeeper) は実行統括だけが持ち、Runtime::advance だけが期限を処理し終えるまで繰り返して進め、互換層へ渡す完了と入力は kome の時刻で区切る (期限の処理の分け方でゲストの結果が変わらない)",
    check: deadlines_caught_up,
    breaks: &[single_batch, advance_elsewhere, keeper_lent, completions_by_host_clock, inputs_by_host_clock],
};
