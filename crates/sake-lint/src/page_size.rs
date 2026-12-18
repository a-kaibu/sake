//! 頁の大きさは `sake-guestmem` の `PAGE_BITS`・`PAGE` の一つだけ (構造レビュー 86fb192 P1-6)。
//!
//! 実行時のメモリ・写しの表・翻訳したブロックの速い経路・試験の道具が、それぞれ 12 や 0x1000 を書くと、
//! どれか一つを変えたときに頁の境がずれる。ここは名前に PAGE を含む定数のうち、値を数で書いたもの
//! (12・0x1000・0xFFF・!0xFFF・`1 << 12`) を sake-guestmem の外で探す。sake-guestmem の定数から作る値は通す。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 頁の大きさを決める所。
const GUESTMEM: &str = "crates/sake-guestmem/";

/// 数だけで書いた式の値 (整数の数・括弧・`!`・`<<`・`-`)。数でない名前を含めば `None`。
fn literal(expr: &syn::Expr) -> Option<u128> {
    if let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(int), .. }) = expr {
        return int.base10_parse().ok();
    }
    if let syn::Expr::Paren(inner) = expr {
        return literal(&inner.expr);
    }
    if let syn::Expr::Unary(syn::ExprUnary { op: syn::UnOp::Not(_), expr, .. }) = expr {
        return literal(expr).map(|value| !value & 0xFFFF_FFFF);
    }
    let syn::Expr::Binary(binary) = expr else { return None };
    let (left, right) = (literal(&binary.left)?, literal(&binary.right)?);
    if matches!(binary.op, syn::BinOp::Shl(_)) {
        u32::try_from(right).ok().and_then(|shift| left.checked_shl(shift))
    } else if matches!(binary.op, syn::BinOp::Sub(_)) {
        left.checked_sub(right)
    } else {
        None
    }
}

/// 頁の大きさの値か (ビット数 12、大きさ 0x1000、頁の中の位置の 0xFFF、頁の先頭の !0xFFF)。
fn page_value(value: u128) -> bool {
    matches!(value, 12 | 0x1000 | 0xFFF | 0xFFFF_F000)
}

/// 名前に PAGE を含み、値を数で書いた定数を集める。
struct Consts {
    found: Vec<(usize, String)>,
}

impl Consts {
    /// # 契約
    /// - 前: なし
    /// - 後: 名前の区切りに PAGE があり、値が頁の大きさの数なら記録する
    /// - 変える: self
    fn check(&mut self, ident: &syn::Ident, expr: &syn::Expr) {
        let name = ident.to_string();
        if name.split('_').any(|part| part == "PAGE") && literal(expr).is_some_and(page_value) {
            self.found.push((ident.span().start().line, format!("頁の大きさ {name} を数で書いている (sake_guestmem::PAGE_BITS・PAGE から作る)")));
        }
    }
}

impl<'ast> Visit<'ast> for Consts {
    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.check(&item.ident, &item.expr);
        syn::visit::visit_item_const(self, item);
    }

    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.check(&item.ident, &item.expr);
        syn::visit::visit_impl_item_const(self, item);
    }
}

/// 頁の大きさは sake-guestmem だけが数で書く。
fn page_size(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", ".rs") {
        if path.starts_with(GUESTMEM) {
            continue;
        }
        let Ok(file) = syn::parse_file(text) else { continue };
        let mut consts = Consts { found: Vec::new() };
        consts.visit_file(&file);
        for (line, message) in consts.found {
            report.add(path, line, message);
        }
    }
}

/// 規則 page-size と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "page-size",
    kind: crate::Kind::Structure,
    about: "頁の大きさは sake-guestmem の PAGE_BITS・PAGE だけが数で書く (場所ごとの 12 や 0x1000 は一つを変えると頁の境がずれる)",
    check: page_size,
    breaks: &[
        |repo| repo.edit("crates/sake/src/copies.rs", |text| text.replacen("use sake_guestmem::{PAGE, PAGE_BITS};", "const PAGE_BITS: u32 = 12;\nconst PAGE: u32 = 1 << PAGE_BITS;", 1)),
        |repo| repo.edit("crates/sake/src/run/sample.rs", |text| text.replacen("const PAGE_MASK: u32 = !(sake_guestmem::PAGE - 1);", "const PAGE_MASK: u32 = !0xfff;", 1)),
    ],
};
