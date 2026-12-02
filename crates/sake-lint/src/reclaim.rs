//! 実体の回収の約束 (レビュー 40582d5 §1): kome が論理的な実体を回収した知らせは、内容の台帳に照らして
//! 一か所で処理し、内容を置けなかった実体の回収を内部の不整合にせず、台帳に無い実体の回収は検出する。
//!
//! - 実行統括の `Effect::BackingReclaimed` の腕は、どれも `self.reclaimed(..)` を呼ぶ (知らせを捨てない)。
//! - 台帳から外す `self.backings.remove(..)` は `reclaimed` の中だけで呼ぶ (結果を捨てる経路を作らない)。
//! - `Backings::insert` は、台帳の項目を作ってから内容を置く (`self.place`)。置けなかった後始末が新しい確保を
//!   要らない。
//!
//! 検出しないもの: `reclaimed` の中の分岐の正しさ (それは `Reclaimed`/`UnknownBacking` の型と網羅の match、
//! 試験 `an_unplaced_backing_waits_for_its_reclaim` と縦断シナリオ vmfail が確かめる)。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report};

/// 実行統括。
const RUN_RS: &str = "crates/sake/src/run.rs";
/// 内容の台帳。
const MEM_RS: &str = "crates/sake/src/mem.rs";

/// 関数ごとに、回収の腕と台帳から外す呼び出しを集める。
struct Reclaims<'a> {
    /// 今いる関数の名前。
    within: String,
    report: &'a mut Report,
}

impl Reclaims<'_> {
    fn enter(&mut self, name: &syn::Ident, block: &syn::Block) {
        let outer = std::mem::replace(&mut self.within, name.to_string());
        self.visit_block(block);
        self.within = outer;
    }
}

impl<'ast> Visit<'ast> for Reclaims<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.enter(&node.sig.ident, &node.block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.enter(&node.sig.ident, &node.block);
    }

    fn visit_arm(&mut self, node: &'ast syn::Arm) {
        let pattern = node.pat.to_token_stream().to_string();
        if pattern.contains("Effect :: BackingReclaimed") {
            let body = node.body.to_token_stream().to_string();
            if !body.contains("self . reclaimed (") {
                let line = syn::spanned::Spanned::span(&node.pat).start().line;
                self.report.add(RUN_RS, line, "Effect::BackingReclaimed の腕が self.reclaimed を呼ばない (台帳に照らさずに回収の知らせを処理している)");
            }
        }
        syn::visit::visit_arm(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        if node.method == "remove" && node.receiver.to_token_stream().to_string() == "self . backings" && self.within != "reclaimed" {
            let line = syn::spanned::Spanned::span(&node.method).start().line;
            self.report.add(RUN_RS, line, format!("台帳から外す self.backings.remove を {} で呼んでいる (reclaimed の中だけで呼ぶ)", self.within));
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// `Backings::insert` の本体の字句で、台帳の項目を作る所が内容を置く所より前にあるか。
fn ledger_first(text: &str, report: &mut Report) -> bool {
    let Ok(file) = report.parsed(text) else { return false };
    file.items.iter().filter_map(|item| if let syn::Item::Impl(block) = item { Some(block) } else { None }).flat_map(|block| &block.items).any(|item| {
        let syn::ImplItem::Fn(function) = item else { return false };
        if function.sig.ident != "insert" {
            return false;
        }
        let body = function.block.to_token_stream().to_string();
        match (body.find("self . ledger . insert ("), body.find("self . place (")) {
            (Some(ledger), Some(place)) => ledger < place,
            (Some(_) | None, None) | (None, Some(_)) => false,
        }
    })
}

/// 回収の知らせは台帳に照らして一か所で処理し、台帳の項目は内容を置く前に作る。
pub fn backing_reclaims(repo: &Repo, report: &mut Report) {
    match report.parsed(repo.text(RUN_RS)) {
        Ok(file) => {
            let mut find = Reclaims { within: String::new(), report };
            find.visit_file(&file);
        }
        Err(error) => report.add(RUN_RS, error.span().start().line, format!("構文木に読めない: {error}")),
    }
    if !repo.text(RUN_RS).contains("fn reclaimed(&mut self, backing: BackingId) -> Result<(), End>") {
        report.add(RUN_RS, 1, "回収の知らせを台帳に照らす reclaimed が無い");
    }
    if !ledger_first(repo.text(MEM_RS), report) {
        report.add(MEM_RS, 1, "Backings::insert が台帳の項目 (self.ledger.insert) を内容を置く (self.place) より前に作っていない");
    }
}

/// 自己試験: 回収の後の知らせを数える所で、台帳から外した結果を捨てる。
pub(crate) fn dropped_result(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replacen("Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,", "Effect::BackingReclaimed { backing } => {\n                    let _ = self.backings.remove(backing);\n                }", 2).replacen("Effect::BackingReclaimed { backing } => {\n                    let _ = self.backings.remove(backing);\n                }", "Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,", 1));
}

/// 自己試験: 回収の知らせを何もせずに捨てる。
pub(crate) fn ignored_reclaim(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replacen("Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,", "Effect::BackingReclaimed { .. } => {}", 1));
}

/// 自己試験: 内容を置いてから台帳の項目を作る (置けなかった後始末が確保を要る)。
pub(crate) fn ledger_after_place(repo: &mut Repo) {
    repo.edit(MEM_RS, |text| {
        text.replace(
            "        self.ledger.insert(backing, Content::Unplaced);\n        if !self.place(region, backing, len) {\n",
            "        if !self.place(region, backing, len) {\n            self.ledger.insert(backing, Content::Unplaced);\n",
        )
    });
}
