//! 閉包の中の型紙と、繰り返しを返す関数の、Flux が止まる形 (OpenGL の PR #234 で見つけたもの)。
//!
//! - 閉包の中の match の腕で、値を持つ列挙の中の、中身の無い値の列挙まで分ける (`Factor::Times(Of::Alpha) if ..`、
//!   `Factor::Times(which @ (Of::Source | Of::Held))`): flux-refineck の place_ty.rs が「index out of bounds: the len is 0」で
//!   止まった (混ぜる係数、sake-gl の frame/blend.rs)。外を分けてから、中をもう一つの match か if で分ける。関数の本体に直に
//!   書いたもの (sake-ssa の lift/sse.rs) と、中の列挙の値にも中身があるもの (sake-wasm の tier/xmm.rs) は止まらない。
//! - 引数を借りる繰り返しを返す関数の篩型の答えを `_` にする (`#[flux_rs::spec(fn(&[u8]) -> _)]` と
//!   `-> impl Iterator<Item = Word> + '_`): flux-fhir-analysis の struct_compat.rs が「index out of bounds: the len is 2」で
//!   止まった (画像の一行の要素、sake-gl の image.rs)。集めた並びを返す。
//! - 二つの並びを組にして、組の形の閉包の filter と組の組の閉包の for_each を続ける
//!   (`new.iter_mut().zip(old).zip(written).filter(|(_, written)| !written).for_each(|((new, old), _)| *new = old)`):
//!   projections.rs が「impossible case reached」で止まった (書いてよい成分だけを書く、sake-gl の frame/pen.rs)。for 文と if で書く。

use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::visit::Visit;
use syn::{Arm, Attribute, Expr, ExprClosure, ExprMethodCall, ImplItemFn, ItemFn, Lifetime, Pat, PatTupleStruct, ReturnType, Signature, Type};

use crate::{Repo, Report};

const NESTED: &str = "閉包の中の match の腕で、列挙の中の列挙まで分けると Flux が ICE で止まる (place_ty.rs の index out of bounds。外を分けてから中を分ける)";
const LEFT_OPEN: &str = "引数を借りる繰り返しを返す関数の篩型の答えを _ にすると Flux が ICE で止まる (struct_compat.rs の index out of bounds。集めた並びを返す)";
const SIFTED: &str = "組の形の閉包の filter の後に組の組の閉包の for_each を続けると Flux が ICE で止まる (impossible case reached。for 文と if で書く)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("flux_rs") {
        return;
    }
    let Ok(file) = report.parsed(text) else { return };
    let mut found = Shapes::default();
    found.visit_file(&file);
    for (span, why) in found.lines {
        report.add(path, span.start().line, why);
    }
}

#[derive(Default)]
struct Shapes {
    closures: usize,
    lines: Vec<(Span, &'static str)>,
}

/// 中身の無い列挙の値の名前 (`Of::Alpha`) の型紙があるか。
#[derive(Default)]
struct Variants(bool);

impl<'ast> Visit<'ast> for Variants {
    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        self.0 |= node.path.segments.len() >= 2;
    }
}

/// 値を持つ列挙の、中の列挙まで分ける型紙があるか。
#[derive(Default)]
struct Nested(bool);

impl<'ast> Visit<'ast> for Nested {
    fn visit_pat_tuple_struct(&mut self, node: &'ast PatTupleStruct) {
        let mut inner = Variants::default();
        node.elems.iter().for_each(|pat| inner.visit_pat(pat));
        self.0 |= node.path.segments.len() >= 2 && inner.0;
    }
}

/// 型の中に寿命の名前があるか。
#[derive(Default)]
struct Borrows(bool);

impl<'ast> Visit<'ast> for Borrows {
    fn visit_lifetime(&mut self, _: &'ast Lifetime) {
        self.0 = true;
    }
}

impl Shapes {
    fn function(&mut self, attrs: &[Attribute], sig: &Signature) {
        let ReturnType::Type(_, output) = &sig.output else { return };
        let mut borrows = Borrows::default();
        borrows.visit_type(output);
        if !matches!(**output, Type::ImplTrait(_)) || !borrows.0 {
            return;
        }
        for attr in attrs {
            let open = matches!(&attr.meta, syn::Meta::List(list) if list.path.segments.first().is_some_and(|first| first.ident == "flux_rs") && list.tokens.to_string().trim_end().ends_with("-> _"));
            if open {
                self.lines.push((attr.span(), LEFT_OPEN));
            }
        }
    }
}

/// 閉包を一つだけ受け取る呼び出しの、その閉包の引数が組なら、組の中身。
fn paired(call: &ExprMethodCall) -> Option<&syn::PatTuple> {
    let Some(Expr::Closure(closure)) = call.args.first() else { return None };
    match closure.inputs.first() {
        Some(Pat::Tuple(pair)) => Some(pair),
        _ => None,
    }
}

impl<'ast> Visit<'ast> for Shapes {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let sifted = matches!(&*node.receiver, Expr::MethodCall(before) if before.method == "filter" && paired(before).is_some());
        let nested = paired(node).is_some_and(|pair| matches!(pair.elems.first(), Some(Pat::Tuple(_))));
        if node.method == "for_each" && sifted && nested {
            self.lines.push((node.method.span(), SIFTED));
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_closure(&mut self, node: &'ast ExprClosure) {
        self.closures = self.closures.saturating_add(1);
        syn::visit::visit_expr_closure(self, node);
        self.closures = self.closures.saturating_sub(1);
    }

    fn visit_arm(&mut self, node: &'ast Arm) {
        let mut nested = Nested::default();
        nested.visit_pat(&node.pat);
        if self.closures > 0 && nested.0 {
            self.lines.push((node.pat.span(), NESTED));
        }
        syn::visit::visit_arm(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        self.function(&node.attrs, &node.sig);
        syn::visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        self.function(&node.attrs, &node.sig);
        syn::visit::visit_impl_item_fn(self, node);
    }
}

const TIMES: &str = "
#[flux_rs::spec(fn(Factor) -> f32)]
fn broken(factor: Factor) -> f32 {
    let term = |factor: Factor| match factor {
        Factor::Zero => 0.0,
        Factor::Times(which @ (Of::Source | Of::Held)) => of(which),
        Factor::Times(which) => 1.0 - of(which),
    };
    term(factor)
}
";

const WORDS: &str = "
#[flux_rs::spec(fn(&[u8]) -> _)]
fn broken(bytes: &[u8]) -> impl Iterator<Item = u8> + '_ {
    bytes.iter().copied()
}
";

const MASKED: &str = "
#[flux_rs::spec(fn(&mut [u8], [u8; 4], [bool; 4]))]
fn broken(new: &mut [u8], old: [u8; 4], written: [bool; 4]) {
    new.iter_mut().zip(old).zip(written).filter(|(_, written)| !written).for_each(|((new, old), _)| *new = old);
}
";

/// 自己試験: 書いてよい成分だけを、filter と for_each の続きで書く (PR #234 の flux の失敗)。
pub(super) fn masked(repo: &mut Repo) {
    repo.append("crates/sake-gl/src/frame/pen.rs", MASKED);
}

/// 自己試験: 混ぜる係数を、閉包の中で列挙の中の列挙まで分ける (PR #234 の flux の失敗)。
pub(super) fn nested_variants(repo: &mut Repo) {
    repo.append("crates/sake-gl/src/frame/blend.rs", TIMES);
}

/// 自己試験: 画像の一行の要素を、借りた繰り返しで返す (PR #234 の flux の失敗)。
pub(super) fn open_answer(repo: &mut Repo) {
    repo.append("crates/sake-gl/src/image.rs", WORDS);
}

#[cfg(test)]
mod tests {
    use super::{MASKED, TIMES, WORDS, check};
    use crate::Report;

    #[test]
    fn only_the_stuck_closures_and_answers_are_found() {
        for (text, from, to, found) in [
            (TIMES, "", "", 1),
            (TIMES, "which @ (Of::Source | Of::Held)", "Of::Source", 1),
            (TIMES, "which @ (Of::Source | Of::Held)", "which", 0),
            (TIMES, "which @ (Of::Source | Of::Held)", "Of::Lane { .. } | Of::Step(_)", 0),
            (TIMES, "let term = |factor: Factor| match", "let term = match", 0),
            (MASKED, "", "", 1),
            (MASKED, ".zip(written).filter(|(_, written)| !written)", ".zip(written)", 0),
            (MASKED, "|((new, old), _)| *new = old", "|(pair, _)| copy(pair)", 0),
            (MASKED, "for_each", "map", 0),
            (WORDS, "", "", 1),
            (WORDS, " + '_", "", 0),
            (WORDS, "-> _)", "-> Vec<u8>)", 0),
            (WORDS, "impl Iterator<Item = u8> + '_", "Bytes<'_>", 0),
        ] {
            let (text, mut report) = (if from.is_empty() { text.to_owned() } else { text.replace(from, to) }, Report::new("flux-ice"));
            check("sample.rs", &text, &mut report);
            assert_eq!(report.findings.len(), found, "{from} {to}");
        }
    }
}
