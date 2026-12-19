//! 実体の回収の知らせを処理する所を一つにする (レビュー 40582d5 §1)。
//!
//! 実行統括 (run.rs) で台帳から外す `self.backings.remove(..)` は `reclaimed` の中だけで呼ぶ。`reclaimed` は
//! 台帳に無い実体の回収を内部の不整合として返すので、他の所で外すと、その結果を捨てる経路ができる。
//!
//! 回収の知らせの腕が `reclaimed` を呼ぶこと、置けなかった実体の回収を不整合にしないこと、`Backings::insert` が
//! 内容を置く前に台帳の項目を作ることは、試験 (docs/guards.toml の backing-reclaims) が確かめる。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 実行統括。
const RUN_RS: &str = "crates/sake/src/run.rs";

/// 関数ごとに、台帳から外す呼び出しを集める。
struct Removes<'a> {
    /// 今いる関数の名前。
    within: String,
    report: &'a mut Report,
}

impl Removes<'_> {
    fn enter(&mut self, name: &syn::Ident, block: &syn::Block) {
        let outer = std::mem::replace(&mut self.within, name.to_string());
        self.visit_block(block);
        self.within = outer;
    }
}

impl<'ast> Visit<'ast> for Removes<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.enter(&node.sig.ident, &node.block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.enter(&node.sig.ident, &node.block);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        if node.method == "remove" && node.receiver.to_token_stream().to_string() == "self . backings" && self.within != "reclaimed" {
            let line = syn::spanned::Spanned::span(&node.method).start().line;
            self.report.add(RUN_RS, line, format!("台帳から外す self.backings.remove を {} で呼んでいる (reclaimed の中だけで呼ぶ)", self.within));
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// 実行統括は台帳から外すのを reclaimed の中だけで行う。
pub fn backing_removes(repo: &Repo, report: &mut Report) {
    match report.parsed(repo.text(RUN_RS)) {
        Ok(file) => {
            let mut find = Removes { within: String::new(), report };
            find.visit_file(&file);
        }
        Err(error) => report.add(RUN_RS, error.span().start().line, format!("構文木に読めない: {error}")),
    }
}

/// 自己試験: 回収の後の知らせを数える所で、台帳から外した結果を捨てる。
pub(crate) fn dropped_result(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replacen("Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,", "Effect::BackingReclaimed { backing } => {\n                    let _ = self.backings.remove(backing);\n                }", 2).replacen("Effect::BackingReclaimed { backing } => {\n                    let _ = self.backings.remove(backing);\n                }", "Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "backing-removes",
    kind: crate::Kind::Structure,
    about: "実行統括は台帳から実体を外すのを reclaimed の中だけで行い、台帳に無い実体の回収を必ず不整合として返す",
    check: backing_removes,
    breaks: &[dropped_result],
};
