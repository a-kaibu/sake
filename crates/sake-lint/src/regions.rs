//! 領域 (分岐でつながるブロックを一つの Wasm の関数にしたもの) の出口は一つで、選ぶときに持ち上げない。
//!
//! 領域の抜け道 (メモリの失敗・実行量切れ・領域の外への分岐) はブロックの数だけ増える。抜け道ごとに状態を記憶へ書くと、体験版の
//! module の大きさが 2.4 倍になり、V8 の翻訳の時間が移る回数の減った分を打ち消した。抜け道は値を局所変数へ移して一つだけの
//! 出口へ移り、出口だけが記憶へ書いてつなぐ。
//!
//! まとめるブロックを選ぶのに持ち上げると、選ばなかったブロックの持ち上げが無駄になる (体験版で約 0.35 秒)。選ぶ所は、読んで
//! 解読するだけの外形 (`sake_ssa::lift::outline`) を使う。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 領域の関数を書く所。
const TIER: &str = "crates/sake-wasm/src/tier/region.rs";
/// 領域のブロックを選ぶ所。
const CHOICE: &str = "crates/sake-wasm/src/region.rs";
/// 出口とその部分 (記憶へ書いてよい関数)。
const EXITS: [&str; 2] = ["region_exit", "store_carried_flags"];
/// 記憶へ状態を書くか、関数から返るか、次のブロックへつなぐ書き方。
const LEAVES: [&str; 9] = ["I32Store", "I64Store", "store_state", "store_entry_registers", "store_flags", "add_steps", "emit :: chain", "Return", "store_carried_flags ("];
/// 持ち上げる関数。
const LIFTS: [&str; 5] = ["lift", "prepare", "prepare_with", "optimize", "simplify"];

/// 出口の外で記憶へ書く関数を集める。
struct Exits<'a> {
    report: &'a mut Report,
}

impl Exits<'_> {
    fn check(&mut self, sig: &syn::Signature, block: &syn::Block) {
        if EXITS.iter().any(|exit| sig.ident == exit) {
            return;
        }
        let body = block.to_token_stream().to_string();
        for leave in LEAVES.iter().filter(|leave| body.contains(*leave)) {
            let line = syn::spanned::Spanned::span(&sig.ident).start().line;
            self.report.add(TIER, line, format!("{} が領域の出口の外で状態を書くか関数を抜ける (`{}`): 抜け道ごとに書くと module が倍の大きさになる。局所変数へ移して region_exit へ `br` する", sig.ident, leave.trim_end_matches(" (")));
        }
    }
}

impl<'ast> Visit<'ast> for Exits<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.check(&node.sig, &node.block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.check(&node.sig, &node.block);
    }
}

/// 選ぶ所で呼ぶ、持ち上げる関数を集める。
struct Lifts<'a> {
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Lifts<'_> {
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*node.func
            && let Some(last) = path.path.segments.last()
            && LIFTS.iter().any(|lift| last.ident == lift)
        {
            let line = syn::spanned::Spanned::span(node).start().line;
            self.report.add(CHOICE, line, format!("領域のブロックを選ぶのに `{}` で持ち上げている: 選ばなかったブロックの持ち上げが無駄になる。外形 (outline) で選ぶ", last.ident));
        }
        syn::visit::visit_expr_call(self, node);
    }
}

/// 領域の出口は一つで、選ぶときに持ち上げない。
fn regions(repo: &Repo, report: &mut Report) {
    match report.parsed(repo.text(TIER)) {
        Ok(file) => Exits { report }.visit_file(&file),
        Err(error) => report.add(TIER, error.span().start().line, format!("構文木に読めない: {error}")),
    }
    match report.parsed(repo.text(CHOICE)) {
        Ok(file) => Lifts { report }.visit_file(&file),
        Err(error) => report.add(CHOICE, error.span().start().line, format!("構文木に読めない: {error}")),
    }
}

/// 自己試験: 抜け道ごとに状態を記憶へ書く形に戻す。
fn every_exit_stores(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replacen("                self.settle_state(step);\n", "                self.store_state(step, false);\n", 1));
}

/// 自己試験: 領域の外への分岐が、出口を通らずに直に返る。
fn branches_return(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replacen("            self.op(Instruction::LocalSet(shared.next));\n            OUT\n", "            self.op(Instruction::Return);\n            OUT\n", 1));
}

/// 自己試験: 選ぶときに持ち上げる形に戻す。
fn choice_lifts(repo: &mut Repo) {
    repo.edit(CHOICE, |text| text.replacen("let part = outline(bus, target, gate, limit);", "let part = shape_of(&sake_ssa::lift::lift(bus, target, gate, limit));", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "region-one-exit",
    kind: crate::Kind::Structure,
    about: "分岐でつながるブロックをまとめた関数 (crates/sake-wasm の tier/region.rs) が状態を記憶へ書いて抜けるのは一つの出口だけで、まとめるブロック (region.rs) は持ち上げずに外形で選ぶ",
    check: regions,
    breaks: &[every_exit_stores, branches_return, choice_lifts],
};
