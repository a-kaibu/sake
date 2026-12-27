//! 式・型・属性の形の見分け。

use proc_macro2::{Delimiter, TokenTree};
use syn::visit::Visit;

use super::names::path_text;

/// 腕が、`Some(x)` か `Ok(x)` の `x` をそのまま返すか。
pub(super) fn passes(pat: &syn::Pat, body: &syn::Expr) -> bool {
    let syn::Pat::TupleStruct(pat) = pat else { return false };
    let wraps = pat.path.segments.last().is_some_and(|last| last.ident == "Some" || last.ident == "Ok");
    match (pat.elems.first(), sole(body)) {
        (Some(syn::Pat::Ident(name)), syn::Expr::Path(path)) => wraps && path.path.is_ident(&name.ident),
        _ => false,
    }
}

/// 一つの式だけの波括弧なら、その式。
const fn sole(body: &syn::Expr) -> &syn::Expr {
    if let syn::Expr::Block(block) = body
        && let [syn::Stmt::Expr(only, None)] = block.block.stmts.as_slice()
    {
        only
    } else {
        body
    }
}

/// 腕が、中身の無いことだけを見るか (`None`・`_`・`Err(_)`)。失敗の中身や型を書いた腕は、どの失敗かを名指している。
pub(super) fn blind(pat: &syn::Pat) -> bool {
    let dropped = |pat: &syn::PatTupleStruct| pat.path.is_ident("Err") && matches!(pat.elems.first(), Some(syn::Pat::Wild(_)));
    matches!(pat, syn::Pat::Wild(_))
        || matches!(pat, syn::Pat::Ident(name) if name.ident == "None")
        || matches!(pat, syn::Pat::Path(path) if path.path.is_ident("None"))
        || matches!(pat, syn::Pat::TupleStruct(pat) if dropped(pat))
}

/// 失敗を伝えるか、そこから出ることのある式か (`?`・`return`・`break`・`continue`・`unreachable`・`abort`・`panic!`)。
///
/// `panic!` は、clippy が定数の計算の中 (起これば組めない) だけに許す。
pub(super) fn leaves(body: &syn::Expr) -> bool {
    let mut found = Leaving(false);
    found.visit_expr(body);
    found.0
}

/// 出る式を見つけたか。閉包の中の `return` と `?` は、閉包から出るだけなので数えない。
struct Leaving(bool);

impl<'ast> Visit<'ast> for Leaving {
    fn visit_expr_return(&mut self, _: &'ast syn::ExprReturn) {
        self.0 = true;
    }

    fn visit_expr_break(&mut self, _: &'ast syn::ExprBreak) {
        self.0 = true;
    }

    fn visit_expr_continue(&mut self, _: &'ast syn::ExprContinue) {
        self.0 = true;
    }

    fn visit_expr_try(&mut self, _: &'ast syn::ExprTry) {
        self.0 = true;
    }

    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        self.0 |= node.path.segments.last().is_some_and(|last| last.ident == "unreachable" || last.ident == "abort");
    }

    fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        self.0 |= node.path.is_ident("panic");
    }
}

/// 意味を持たない基本の型。同じ型の引数が並ぶと、呼ぶ側が順を取り違えてもコンパイルが通る。
const PRIMITIVES: [&str; 13] = ["bool", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize"];

/// 引数の型 `ty` が呼ぶ側に書かせる基本の型。組の要素と、要素に名前を付けて受ける配列 (`[width, height]: [u32; 2]`) の要素も、
/// 並べて書くのは同じなので数える。
pub(super) fn primitives(pattern: &syn::Pat, ty: &syn::Type, out: &mut Vec<String>) {
    match (pattern, ty) {
        (_, syn::Type::Path(path)) => out.extend(path.path.get_ident().map(ToString::to_string).filter(|name| PRIMITIVES.contains(&name.as_str()))),
        (_, syn::Type::Tuple(tuple)) => tuple.elems.iter().for_each(|element| primitives(pattern, element, out)),
        (syn::Pat::Slice(names), syn::Type::Array(array)) => names.elems.iter().for_each(|name| primitives(name, &array.elem, out)),
        _ => {}
    }
}

/// 計算をするメソッドの名前の頭と、名前。
const ARITHMETIC: [&str; 4] = ["wrapping_", "checked_", "saturating_", "overflowing_"];
const ARITHMETIC_NAMES: [&str; 9] = ["abs_diff", "div_ceil", "div_euclid", "isqrt", "mul_add", "pow", "rem_euclid", "rotate_left", "rotate_right"];

/// `method` が計算のメソッドか。
fn arithmetic(method: &str) -> bool {
    ARITHMETIC.iter().any(|head| method.starts_with(head)) || ARITHMETIC_NAMES.contains(&method)
}

/// 決まった数か (数そのものか、定数の名前)。
fn constant(expr: &syn::Expr) -> bool {
    let named = |path: &syn::ExprPath| path.path.segments.last().is_some_and(|last| !last.ident.to_string().contains(|letter: char| letter.is_ascii_lowercase()));
    matches!(expr, syn::Expr::Lit(_)) || matches!(expr, syn::Expr::Path(path) if named(path))
}

/// メソッドの呼び出しが計算か。決まった数だけ進める `at.wrapping_add(4)` は、構造体の欄の番地と数え上げなので除く。
pub(super) fn calculates(node: &syn::ExprMethodCall) -> bool {
    let method = node.method.to_string();
    let step = ["_add", "_sub"].iter().any(|end| method.ends_with(end)) && node.args.first().is_some_and(constant);
    arithmetic(&method) && !step
}

/// 二項の演算が計算か。印を合わせる `A | B` は除く (ずらして組む `a << 8 | b` は `<<` で数える)。
pub(super) const fn computes(op: &syn::BinOp) -> bool {
    use syn::BinOp::{Add, AddAssign, BitAnd, BitAndAssign, BitXor, BitXorAssign, Div, DivAssign, Mul, MulAssign, Rem, RemAssign, Shl, ShlAssign, Shr, ShrAssign, Sub, SubAssign};
    matches!(
        op,
        Add(_) | AddAssign(_) | BitAnd(_) | BitAndAssign(_) | BitXor(_) | BitXorAssign(_) | Div(_) | DivAssign(_) | Mul(_) | MulAssign(_) | Rem(_) | RemAssign(_) | Shl(_) | ShlAssign(_) | Shr(_) | ShrAssign(_) | Sub(_) | SubAssign(_)
    )
}

/// 比べる演算の片側 `side` が、印を見るだけの `値 & 印` なら、その式。
pub(super) fn flag_test(side: &syn::Expr) -> Option<&syn::ExprBinary> {
    if let syn::Expr::Paren(inner) = side {
        return flag_test(&inner.expr);
    }
    if let syn::Expr::Binary(inner) = side
        && matches!(inner.op, syn::BinOp::BitAnd(_))
    {
        return Some(inner);
    }
    None
}

/// 本体に、分岐・繰り返し・計算・比較・閉包・マクロのどれかがあるか。値を渡すだけの関数には、確かめる性質が無い。
pub(super) struct Deciding(pub(super) bool);

impl<'ast> Visit<'ast> for Deciding {
    fn visit_expr(&mut self, node: &'ast syn::Expr) {
        use syn::Expr::{Binary, Closure, ForLoop, If, Let, Loop, Macro, Match, MethodCall, While};
        self.0 |= matches!(node, Binary(_) | Closure(_) | ForLoop(_) | If(_) | Let(_) | Loop(_) | Macro(_) | Match(_) | While(_))
            || matches!(node, MethodCall(call) if arithmetic(&call.method.to_string()));
        syn::visit::visit_expr(self, node);
    }

    fn visit_local_init(&mut self, node: &'ast syn::LocalInit) {
        self.0 |= node.diverge.is_some();
        syn::visit::visit_local_init(self, node);
    }

    fn visit_item(&mut self, _: &'ast syn::Item) {}
}

/// 属性が、答えを篩型で絞る Flux の証明 (`flux_rs::sig(fn(a: u32) -> Page[a / 4096])`) か。
/// `->` の後ろに、型の名前に付く添え字 (`Page[n]`) か、条件の付いた型 (`u32{v: v < 9}`) があれば絞っている。
pub(super) fn refines(attribute: &syn::Attribute) -> bool {
    let syn::Meta::List(list) = &attribute.meta else { return false };
    if !["flux_rs::sig", "flux_rs::spec"].contains(&path_text(&list.path).as_str()) {
        return false;
    }
    let trees: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
    let arrow = trees.windows(2).rposition(|pair| matches!(pair, [TokenTree::Punct(dash), TokenTree::Punct(head)] if dash.as_char() == '-' && head.as_char() == '>'));
    arrow.and_then(|at| trees.get(at..)).is_some_and(|answer| answer.windows(2).any(|pair| matches!(pair, [TokenTree::Ident(_), TokenTree::Group(group)] if group.delimiter() != Delimiter::Parenthesis)))
}

/// 属性が、組み立ての間に rustc だけが呼ぶマクロの入り口 (`#[proc_macro_derive(..)]` など) の印か。試験からは呼べない。
pub(super) fn macro_entry(attribute: &syn::Attribute) -> bool {
    attribute.path().get_ident().is_some_and(|name| name.to_string().starts_with("proc_macro"))
}
