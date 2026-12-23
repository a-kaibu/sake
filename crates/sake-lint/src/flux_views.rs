//! 規則 flux-views: 篩型の検査器 (Flux) が止まる、配列の型紙と動的な閉包の形。列挙子の中の借りた配列を型紙で分ける、配列の要素ごとに
//! 中身を持つ列挙子を型紙で選ぶ、引数を持つ閉包を `dyn Fn` にする、for 文の中で
//! 欄の組を条件つきの腕で二度分ける、閉包の take_while の後に閉包の map か find を続ける。

use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::parse::ParseStream;
use syn::visit::Visit;
use syn::{Expr, ExprForLoop, ExprMatch, ExprMethodCall, Macro, Pat, PatReference, PatSlice, PatTupleStruct, Token, TypeParamBound, TypeTraitObject};

use crate::{Report, Repo, Rule};

const BORROWED: &str = "列挙子の中の借りた配列を型紙 (Some(&[a, ..])) で分けると Flux が ICE で止まる (place_ty.rs の index out of bounds。名前で受けて let で分ける)";
const CHOSEN: &str = "配列の要素の列挙子を配列の型紙 ([T { x: Some(a), .. }, ..] か [(T { x: Some(a), .. }, b)]) で選ぶと Flux が ICE で止まる (map で取り出して zip で合わせる)";
const DYNAMIC: &str = "引数を持つ閉包を dyn Fn にすると Flux が ICE で止まる (infer.rs の assertion left == right。列挙子とメソッドか、型引数で渡す)";
const OPENED: &str = "for 文の中で、値の欄の組 ((x.a, x.b)) を、同じ型紙の二つの腕 (初めの腕は if の条件つき) で二度分ける (初めは中身を持つ列挙子) と Flux が ICE で止まる (type_env.rs の unexpected types。is_some などの条件で分ける)";
const LED: &str = "閉包の take_while の後に閉包の map か find を続けると Flux が ICE で止まる (projections.rs の impossible case reached。map は map_while の一つの閉包にし、find は partition_point で範囲を先に決める)";

/// 製品のクレートに、Flux が止まる型紙と動的な閉包が無い。
fn flux_views(repo: &Repo, report: &mut Report) {
    crate::flux_arms::each_checked(repo, report, check);
}

fn check(path: &str, text: &str, report: &mut Report) {
    let Ok(file) = report.parsed(text) else { return };
    let mut views = Views::default();
    views.visit_file(&file);
    for (line, why) in views.0 {
        report.add(path, line, why);
    }
}

/// 型紙の中の、中身を持つ列挙子。
#[derive(Default)]
struct Variants(bool);

impl<'ast> Visit<'ast> for Variants {
    fn visit_pat_tuple_struct(&mut self, _node: &'ast PatTupleStruct) {
        self.0 = true;
    }
}

/// `node` が閉包を渡す `name` の呼び出しか。
pub(crate) fn closes(node: &ExprMethodCall, name: &str) -> bool {
    node.method == name && matches!(node.args.first(), Some(Expr::Closure(_)))
}

/// `node` が欄の組を、同じ型紙の条件のある腕と次の腕で二度分けるか (初めの型紙は中身を持つ列挙子)。
fn opens(node: &ExprMatch) -> bool {
    if !matches!(*node.expr, Expr::Tuple(_)) {
        return false;
    }
    let retried: Vec<bool> = node
        .arms
        .windows(2)
        .filter_map(|pair| {
            let [first, second] = pair else { return None };
            let mut variants = Variants::default();
            variants.visit_pat(&first.pat);
            (first.guard.is_some() && first.pat.to_token_stream().to_string() == second.pat.to_token_stream().to_string()).then_some(variants.0)
        })
        .collect();
    retried.len() > 1 && retried.first() == Some(&true)
}

/// for 文の中の、組を二度分ける match の行。中の for 文は、その文の番で見る。
#[derive(Default)]
struct Matches(Vec<usize>);

impl<'ast> Visit<'ast> for Matches {
    fn visit_expr_for_loop(&mut self, _node: &'ast ExprForLoop) {}

    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if opens(node) {
            self.0.push(node.match_token.span.start().line);
        }
        syn::visit::visit_expr_match(self, node);
    }
}

/// `matches!` の中身の、値と型紙 (条件は読み捨てる)。
fn matched(input: ParseStream<'_>) -> syn::Result<(Expr, Pat)> {
    let value = input.parse()?;
    input.parse::<Token![,]>()?;
    let pat = Pat::parse_multi_with_leading_vert(input)?;
    input.parse::<TokenStream>()?;
    Ok((value, pat))
}

/// 止まる形の行と理由。
#[derive(Default)]
struct Views(Vec<(usize, &'static str)>);

impl<'ast> Visit<'ast> for Views {
    fn visit_expr_for_loop(&mut self, node: &'ast ExprForLoop) {
        let mut matches = Matches::default();
        matches.visit_block(&node.body);
        self.0.extend(matches.0.into_iter().map(|line| (line, OPENED)));
        syn::visit::visit_expr_for_loop(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if (closes(node, "map") || closes(node, "find")) && matches!(&*node.receiver, Expr::MethodCall(before) if closes(before, "take_while")) {
            self.0.push((node.method.span().start().line, LED));
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_pat_tuple_struct(&mut self, node: &'ast PatTupleStruct) {
        for inner in &node.elems {
            if let Pat::Reference(PatReference { and_token, pat, .. }) = inner
                && matches!(**pat, Pat::Slice(_))
            {
                self.0.push((and_token.span.start().line, BORROWED));
            }
        }
        syn::visit::visit_pat_tuple_struct(self, node);
    }

    fn visit_pat_slice(&mut self, node: &'ast PatSlice) {
        let mut found = Variants::default();
        for inner in node.elems.iter().filter(|inner| matches!(inner, Pat::Struct(_) | Pat::Tuple(_))) {
            found.visit_pat(inner);
        }
        if found.0 {
            self.0.push((node.bracket_token.span.open().start().line, CHOSEN));
        }
        syn::visit::visit_pat_slice(self, node);
    }

    /// `matches!(値, 型紙)` は構文木では字句の列なので、値と型紙に読み直して同じ形を探す。
    fn visit_macro(&mut self, node: &'ast Macro) {
        if node.path.is_ident("matches")
            && let Ok((value, pat)) = node.parse_body_with(matched)
        {
            let mut inner = Views::default();
            inner.visit_expr(&value);
            inner.visit_pat(&pat);
            self.0.extend(inner.0);
        }
    }

    fn visit_type_trait_object(&mut self, node: &'ast TypeTraitObject) {
        for bound in &node.bounds {
            if let TypeParamBound::Trait(bound) = bound
                && let Some(last) = bound.path.segments.last()
                && last.ident == "Fn"
                && matches!(&last.arguments, syn::PathArguments::Parenthesized(inputs) if !inputs.inputs.is_empty())
            {
                self.0.push((last.ident.span().start().line, DYNAMIC));
            }
        }
        syn::visit::visit_type_trait_object(self, node);
    }
}

const BORROWS: &str = "
fn alpha(alphas: Option<&[u8; 2]>) -> u8 {
    match alphas {
        None => 255,
        Some(&[a, b]) => a.max(b),
    }
}
";

const ASKED: &str = "
fn repeats(sub: Option<&[u8]>) -> bool {
    matches!(sub, Some(&[3..=255, 1, ..]) if sub.is_some())
}
";

const CHOICE: &str = "
fn spatial(corners: &[Vertex; 2]) -> bool {
    if let [Vertex { clip: Some(a), .. }, Vertex { clip: Some(b), .. }] = *corners { a == b } else { false }
}
";

const PAIRED: &str = "
fn shape(figure: &Figure) -> Option<Rect> {
    if let [(Outline { kind: Kind::Rectangle(rect), .. }, stages)] = figure.parts.as_slice() && stages.is_empty() { Some(*rect) } else { None }
}
";

const CLOSURE: &str = "
fn any(places: &[[f32; 2]; 3]) -> bool {
    let any = |test: &dyn Fn(f32, f32) -> bool| places.iter().any(|[x, y]| test(*x, *y));
    any(&|x, _| x < 0.0)
}
";

const OPENING: &str = "
fn stray<I: Iterator<Item = Coordinates>>(stages: I, count: u32, index: usize) -> Stray {
    for coordinates in stages {
        match (coordinates.origin, coordinates.transform) {
            (Origin::Set, None) => {}
            (Origin::Set, Some(_)) if coordinates.set >= count => {}
            (Origin::Set, Some(_)) => return Stray::First,
            (Origin::Normal | Origin::Position | Origin::Reflection, _) if index == 0 => return Stray::First,
            (Origin::Normal | Origin::Position | Origin::Reflection, _) => return Stray::Made(coordinates),
        }
    }
    Stray::Zero
}
";

const LEADING: &str = "
fn sum(stages: &[(bool, u32)]) -> u32 {
    stages.iter().take_while(|stage| stage.0).map(|stage| stage.1).sum()
}
";

const SEEKING: &str = "
fn corner(edges: &[(u32, bool)], end: u32) -> Option<&(u32, bool)> {
    edges.iter().take_while(|edge| edge.0 < end).find(|edge| edge.1)
}
";

/// 自己試験: 塊のアルファのバイトを、列挙子の中の配列の型紙で分ける。
fn borrowing(repo: &mut Repo) {
    repo.append("crates/sake-raster/src/fixed3d/block.rs", BORROWS);
}

/// 自己試験: 繰り返しの拡張かを、`matches!` の中の借りた配列の型紙で確かめる。
fn asking(repo: &mut Repo) {
    repo.append("crates/sake-image/src/file/meta/gif.rs", ASKED);
}

/// 自己試験: 変換する頂点だけの三角形を、配列の型紙で選ぶ。
fn choosing(repo: &mut Repo) {
    repo.append("crates/sake-raster/src/fixed3d/draw.rs", CHOICE);
}

/// 自己試験: 辺の外の頂点を探す閉包を、動的な閉包の引数で受ける。
fn dynamic(repo: &mut Repo) {
    repo.append("crates/sake-raster/src/fixed3d/clip.rs", CLOSURE);
}

/// 自己試験: 段の座標の作り方を、元と行列の組の型紙で選ぶ。
fn opening(repo: &mut Repo) {
    repo.append("crates/sake-raster/src/fixed3d/texgen.rs", OPENING);
}

/// 自己試験: 初めの無効な段までの作り方を、take_while と map で集める。
fn leading(repo: &mut Repo) {
    repo.append("crates/sake-raster/src/fixed3d/vertex.rs", LEADING);
}

/// 自己試験: 位置の近くの角を、take_while と find で探す。
fn seeking(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d2d1/dash.rs", SEEKING);
}

/// 自己試験: 変換の無い長方形だけの図形を、組の配列の型紙で選ぶ。
fn pairing(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d2d1/paint.rs", PAIRED);
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "flux-views",
    kind: crate::Kind::Structure,
    about: "製品のクレートに、篩型の検査器 (Flux) が止まる配列の型紙と動的な閉包 (列挙子の中の借りた配列の型紙、要素の列挙子を選ぶ配列の型紙、引数を持つ dyn Fn、for 文の中で欄の組を条件つきの腕で二度分ける match、take_while の後の map と find) を書かない",
    check: flux_views,
    breaks: &[borrowing, asking, choosing, dynamic, opening, leading, seeking, pairing],
};

#[cfg(test)]
mod tests {
    use super::{ASKED, BORROWS, CHOICE, CLOSURE, LEADING, OPENING, PAIRED, SEEKING, check};
    use crate::Report;

    fn count(text: &str) -> usize {
        let mut report = Report::new("flux-views");
        check("sample.rs", text, &mut report);
        report.findings.len()
    }

    /// 八つの形 (Flux で一つずつ確かめた形) を見つけ、書き換えた形は見つけない。
    #[test]
    fn each_stopping_shape_is_found_and_its_rewrite_is_not() {
        for (text, from, to) in [
            (BORROWS, "Some(&[a, b]) => a.max(b)", "Some(bytes) => { let [a, b] = *bytes; a.max(b) }"),
            (ASKED, "matches!(sub, Some(&[3..=255, 1, ..]) if sub.is_some())", "sub.is_some_and(|sub| sub.first().is_some_and(|count| *count >= 3) && sub.get(1) == Some(&1))"),
            (CHOICE, "if let [Vertex { clip: Some(a), .. }, Vertex { clip: Some(b), .. }] = *corners { a == b } else { false }", "let [a, b] = corners.map(|vertex| vertex.clip); a.zip(b).is_some_and(|(a, b)| a == b)"),
            (PAIRED, "[(Outline { kind: Kind::Rectangle(rect), .. }, stages)] = figure.parts.as_slice()", "[part] = figure.parts.as_slice() && let Kind::Rectangle(rect) = part.0.kind"),
            (CLOSURE, "test: &dyn Fn(f32, f32) -> bool", "test: fn(f32, f32) -> bool"),
            (OPENING, " if coordinates.set >= count", ""),
            (OPENING, " if index == 0", ""),
            (LEADING, "take_while(|stage| stage.0).map(|stage| stage.1)", "map_while(|stage| stage.0.then_some(stage.1))"),
            (SEEKING, "take_while(|edge| edge.0 < end).find(", "take(edges.partition_point(|edge| edge.0 < end)).find("),
        ] {
            assert_eq!(count(text), 1, "{text}");
            assert_eq!(count(&text.replace(from, to)), 0, "{to}");
        }
    }
}
