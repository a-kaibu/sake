//! 構文木と字句の列で見る、ファイルの事実。
//!
//! 行の文字列で探すと、コメントの中の語を書いた事として数え、別名 (`use std as platform`)、
//! マクロ (`println!`)、行をまたぐ宣言 (型を次の行に書いた static)、条件付きの属性
//! (`cfg_attr(.., allow(..))`) を見落とす。ここでは syn の構文木と proc-macro2 の字句の列から、
//! 別名を解いた道筋・呼んだマクロ・可変な大域の状態・lint を黙らせる属性 を集める。

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::{Report, Unreadable};

/// 内部可変の型の名前 (`Atomic` で始まる名前も)。
const INTERIOR: [&str; 9] = ["Mutex", "RwLock", "Cell", "RefCell", "UnsafeCell", "OnceLock", "LazyLock", "OnceCell", "LazyCell"];

/// 可変な大域の状態の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Global {
    /// プロセスの全てのスレッドが共有する (static mut、内部可変の型の static)。並べて走る試験が互いに見る。
    Process,
    /// スレッドごと (thread_local!)。
    Thread,
}

/// 値が無いときの代わりの値の選び方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fallback {
    /// 理由を書かない標準のメソッド (`unwrap_or` など) の名前。
    Unexplained(String),
    /// `Result` の失敗を捨ててから理由を書いた (`.ok().absent(..)`)。
    Dropped,
    /// Windows の記録の名前 (`Absent::Windows("NAME")`)。
    Golden(String),
}

/// 理由を書かずに代わりの値を選ぶ、標準のメソッド。
const UNEXPLAINED: [&str; 5] = ["unwrap_or", "unwrap_or_default", "unwrap_or_else", "map_or", "map_or_else"];

/// 一つのファイルの事実。行は 1 始まり。
#[derive(Debug, Default)]
pub(crate) struct Facts {
    /// 別名を解いた道筋 (`platform::fs::read` は `use std as platform` の下で `std::fs::read`)。
    /// use の木の葉と、glob (`std::io::*`) も含む。
    pub(crate) paths: Vec<(usize, String)>,
    /// 呼んだマクロの、別名を解いた道筋。
    pub(crate) macros: Vec<(usize, String)>,
    /// 可変な大域の状態 (static mut、内部可変の型の static、thread_local!) の行と種類。
    pub(crate) globals: Vec<(usize, Global)>,
    /// 呼んだメソッドの行と名前。
    pub(crate) methods: Vec<(usize, String)>,
    /// 外の関数の宣言 (`extern "C" { .. }`) の行。
    pub(crate) foreign: Vec<usize>,
    /// 値が無いときの代わりの値を選ぶ呼び出し (試験の mod の中は除く)。
    pub(crate) fallbacks: Vec<(usize, Fallback)>,
    /// 同じ基本の型の引数を二つ以上取る `pub fn` の行と名前 (試験の mod の中は除く)。
    pub(crate) swappable: Vec<(usize, String)>,
    /// 関数の本体の中の計算 (算術・ビット演算) の行 (試験の mod の中は除く)。
    pub(crate) calculations: Vec<usize>,
    /// 分岐か計算をする `pub fn` の行と名前 (試験の mod の中は除く)。
    pub(crate) deciding: Vec<(usize, String)>,
}

impl Facts {
    /// `text` の事実。
    pub(crate) fn read(text: &str) -> Result<Self, Unreadable> {
        let stream = TokenStream::from_str(text).map_err(|error| Unreadable { line: error.span().start().line, why: error.to_string() })?;
        let file = syn::parse2(stream.clone()).map_err(|error| Unreadable { line: error.span().start().line, why: error.to_string() })?;
        let mut names = Names::default();
        names.visit_file(&file);
        let aliases = names.resolved();
        let interior = interior_types(&names.types, &aliases);
        let mut collect = Collect { aliases: &aliases, interior: &interior, testing: false, body: false, facts: Self::default() };
        collect.facts.paths.extend(names.leaves.iter().map(|(line, path)| (*line, resolve(&aliases, path))));
        collect.visit_file(&file);
        fallbacks(stream, &mut collect.facts.fallbacks);
        Ok(collect.facts)
    }
}

/// 道筋 `path` が `pattern` (区切りごと) の下にあるか。glob (`std::io::*`) は、`pattern` をその中に持てば下にある。
pub(crate) fn reaches(path: &str, pattern: &str) -> bool {
    let under = |path: &str, pattern: &str| path == pattern || path.strip_prefix(pattern).is_some_and(|rest| rest.starts_with("::"));
    under(path, pattern) || path.strip_suffix("::*").is_some_and(|glob| glob.is_empty() || under(pattern, glob))
}

/// 一つ目の集め: use の別名、use の木の葉、型の別名。
#[derive(Default)]
struct Names {
    /// 名前から、その名前が指す道筋。
    aliases: BTreeMap<String, String>,
    /// use の木の葉の道筋 (glob は `::*` で終わる)。
    leaves: Vec<(usize, String)>,
    /// 型の別名 (`type A = ..;`) の名前と、右辺に出る道筋。
    types: Vec<(String, Vec<String>)>,
}

impl Names {
    /// use の木 `tree` を `prefix` の下で広げる。
    fn tree(&mut self, line: usize, prefix: &[String], tree: &syn::UseTree) {
        let joined = |name: &str| if name == "self" { prefix.join("::") } else { prefix.iter().map(String::as_str).chain([name]).collect::<Vec<_>>().join("::") };
        match tree {
            syn::UseTree::Path(next) => {
                let mut longer = prefix.to_vec();
                longer.push(next.ident.to_string());
                self.tree(line, &longer, &next.tree);
            }
            syn::UseTree::Name(name) => {
                let full = joined(&name.ident.to_string());
                let own = if name.ident == "self" { prefix.last().cloned().unwrap_or_default() } else { name.ident.to_string() };
                self.aliases.insert(own, full.clone());
                self.leaves.push((line, full));
            }
            syn::UseTree::Rename(rename) => {
                let full = joined(&rename.ident.to_string());
                if rename.rename != "_" {
                    self.aliases.insert(rename.rename.to_string(), full.clone());
                }
                self.leaves.push((line, full));
            }
            syn::UseTree::Glob(_) => self.leaves.push((line, format!("{}::*", prefix.join("::")))),
            syn::UseTree::Group(group) => group.items.iter().for_each(|item| self.tree(line, prefix, item)),
        }
    }

    /// 別名の右辺の別名を解いた表。
    fn resolved(&self) -> BTreeMap<String, String> {
        let mut out = self.aliases.clone();
        for _ in 0..8 {
            let next: BTreeMap<String, String> = out.iter().map(|(name, path)| (name.clone(), resolve_except(&out, path, name))).collect();
            if next == out {
                break;
            }
            out = next;
        }
        out
    }
}

impl<'ast> Visit<'ast> for Names {
    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        self.tree(node.span().start().line, &[], &node.tree);
    }

    fn visit_item_extern_crate(&mut self, node: &'ast syn::ItemExternCrate) {
        let name = node.rename.as_ref().map_or_else(|| node.ident.to_string(), |(_, rename)| rename.to_string());
        self.aliases.insert(name, node.ident.to_string());
        self.leaves.push((node.span().start().line, node.ident.to_string()));
    }

    fn visit_item_type(&mut self, node: &'ast syn::ItemType) {
        let mut paths = TypePaths::default();
        paths.visit_type(&node.ty);
        self.types.push((node.ident.to_string(), paths.found));
        syn::visit::visit_item_type(self, node);
    }
}

/// 型の中の道筋。
#[derive(Default)]
struct TypePaths {
    found: Vec<String>,
}

impl<'ast> Visit<'ast> for TypePaths {
    fn visit_path(&mut self, node: &'ast syn::Path) {
        self.found.push(path_text(node));
        syn::visit::visit_path(self, node);
    }
}

/// `path` の区切りを `::` でつないだもの (先頭の `::` は落とす)。
fn path_text(path: &syn::Path) -> String {
    path.segments.iter().map(|segment| segment.ident.to_string()).collect::<Vec<_>>().join("::")
}

/// `path` の先頭の名前を別名の表で解く。
fn resolve(aliases: &BTreeMap<String, String>, path: &str) -> String {
    resolve_except(aliases, path, "")
}

/// `path` の先頭の名前を、名前 `own` 以外の別名で解く (別名が自分を指す `use std;` を解き続けない)。
fn resolve_except(aliases: &BTreeMap<String, String>, path: &str, own: &str) -> String {
    let (head, rest) = path.split_once("::").map_or((path, None), |(head, rest)| (head, Some(rest)));
    match aliases.get(head) {
        Some(target) if head != own && target != head => rest.map_or_else(|| target.clone(), |rest| format!("{target}::{rest}")),
        Some(_) | None => path.to_owned(),
    }
}

/// 道筋が内部可変の型を指すか。
fn interior_path(path: &str, interior: &BTreeSet<String>) -> bool {
    path.split("::").any(|segment| segment.starts_with("Atomic") || INTERIOR.contains(&segment) || interior.contains(segment))
}

/// 内部可変の型を右辺に持つ型の別名 (別名の別名も)。
fn interior_types(types: &[(String, Vec<String>)], aliases: &BTreeMap<String, String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for _ in 0..=types.len() {
        let before = out.len();
        for (name, paths) in types {
            if paths.iter().any(|path| interior_path(&resolve(aliases, path), &out)) {
                out.insert(name.clone());
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}

/// 二つ目の集め: 道筋、マクロ、大域の状態、呼び出し。
struct Collect<'a> {
    aliases: &'a BTreeMap<String, String>,
    interior: &'a BTreeSet<String>,
    /// `#[cfg(test)]` の mod の中か。
    testing: bool,
    /// 関数の本体の中か (定数の初めの値は、組む時に決まるので外)。
    body: bool,
    facts: Facts,
}

impl Collect<'_> {
    /// 中身 (`found` の腕) をそのまま返し、無ければ `other` にする `match` か `if let` を、理由の無い代わりの値として数える。
    fn choice(&mut self, line: usize, found: (&syn::Pat, &syn::Expr), other: &syn::Expr) {
        if !self.testing && passes(found.0, found.1) && !leaves(other) {
            self.facts.fallbacks.push((line, Fallback::Unexplained("Some(x) => x".to_owned())));
        }
    }
}

/// 腕が、`Some(x)` か `Ok(x)` の `x` をそのまま返すか。
fn passes(pat: &syn::Pat, body: &syn::Expr) -> bool {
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
fn blind(pat: &syn::Pat) -> bool {
    let dropped = |pat: &syn::PatTupleStruct| pat.path.is_ident("Err") && matches!(pat.elems.first(), Some(syn::Pat::Wild(_)));
    matches!(pat, syn::Pat::Wild(_))
        || matches!(pat, syn::Pat::Ident(name) if name.ident == "None")
        || matches!(pat, syn::Pat::Path(path) if path.path.is_ident("None"))
        || matches!(pat, syn::Pat::TupleStruct(pat) if dropped(pat))
}

/// 失敗を伝えるか、そこから出ることのある式か (`?`・`return`・`break`・`continue`・`unreachable`・`abort`・`panic!`)。
///
/// `panic!` は、clippy が定数の計算の中 (起これば組めない) だけに許す。
fn leaves(body: &syn::Expr) -> bool {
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
fn primitives(pattern: &syn::Pat, ty: &syn::Type, out: &mut Vec<String>) {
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
fn calculates(node: &syn::ExprMethodCall) -> bool {
    let method = node.method.to_string();
    let step = ["_add", "_sub"].iter().any(|end| method.ends_with(end)) && node.args.first().is_some_and(constant);
    arithmetic(&method) && !step
}

/// 二項の演算が計算か。印を合わせる `A | B` は除く (ずらして組む `a << 8 | b` は `<<` で数える)。
const fn computes(op: &syn::BinOp) -> bool {
    use syn::BinOp::{Add, AddAssign, BitAnd, BitAndAssign, BitXor, BitXorAssign, Div, DivAssign, Mul, MulAssign, Rem, RemAssign, Shl, ShlAssign, Shr, ShrAssign, Sub, SubAssign};
    matches!(
        op,
        Add(_) | AddAssign(_) | BitAnd(_) | BitAndAssign(_) | BitXor(_) | BitXorAssign(_) | Div(_) | DivAssign(_) | Mul(_) | MulAssign(_) | Rem(_) | RemAssign(_) | Shl(_) | ShlAssign(_) | Shr(_) | ShrAssign(_) | Sub(_) | SubAssign(_)
    )
}

/// 比べる演算の片側 `side` が、印を見るだけの `値 & 印` なら、その式。
fn flag_test(side: &syn::Expr) -> Option<&syn::ExprBinary> {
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
struct Deciding(bool);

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
fn refines(attribute: &syn::Attribute) -> bool {
    let syn::Meta::List(list) = &attribute.meta else { return false };
    if !["flux_rs::sig", "flux_rs::spec"].contains(&path_text(&list.path).as_str()) {
        return false;
    }
    let trees: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
    let arrow = trees.windows(2).rposition(|pair| matches!(pair, [TokenTree::Punct(dash), TokenTree::Punct(head)] if dash.as_char() == '-' && head.as_char() == '>'));
    arrow.and_then(|at| trees.get(at..)).is_some_and(|answer| answer.windows(2).any(|pair| matches!(pair, [TokenTree::Ident(_), TokenTree::Group(group)] if group.delimiter() != Delimiter::Parenthesis)))
}

/// 属性が、組み立ての間に rustc だけが呼ぶマクロの入り口 (`#[proc_macro_derive(..)]` など) の印か。試験からは呼べない。
fn macro_entry(attribute: &syn::Attribute) -> bool {
    attribute.path().get_ident().is_some_and(|name| name.to_string().starts_with("proc_macro"))
}

impl Collect<'_> {
    /// 公開の関数 `sig` の本体 `body` が分岐か計算をし、答えが Flux の篩型 (`attributes`) で証明されていないなら覚える。
    fn decides(&mut self, (attributes, vis): (&[syn::Attribute], &syn::Visibility), sig: &syn::Signature, body: &syn::Block) {
        let mut deciding = Deciding(false);
        deciding.visit_block(body);
        if deciding.0 && !self.testing && !attributes.iter().any(|attribute| refines(attribute) || macro_entry(attribute)) && matches!(vis, syn::Visibility::Public(_)) {
            self.facts.deciding.push((sig.ident.span().start().line, sig.ident.to_string()));
        }
    }

    /// `body` を、関数の本体の中 (`inside`) か外かとして見る。
    fn within(&mut self, inside: bool, body: impl FnOnce(&mut Self)) {
        let outer = core::mem::replace(&mut self.body, inside);
        body(self);
        self.body = outer;
    }

    /// 関数の本体の中の計算なら覚える。
    fn calculation(&mut self, line: usize) {
        if self.body && !self.testing {
            self.facts.calculations.push(line);
        }
    }

    /// 公開の関数 `sig` が、同じ基本の型の引数を二つ以上取るなら覚える。
    fn signature(&mut self, vis: &syn::Visibility, sig: &syn::Signature) {
        if self.testing || !matches!(vis, syn::Visibility::Public(_)) {
            return;
        }
        let mut found = Vec::new();
        for input in &sig.inputs {
            if let syn::FnArg::Typed(typed) = input {
                primitives(&typed.pat, &typed.ty, &mut found);
            }
        }
        found.sort_unstable();
        if found.windows(2).any(|pair| matches!(pair, [first, second] if first == second)) {
            self.facts.swappable.push((sig.ident.span().start().line, sig.ident.to_string()));
        }
    }
}

impl<'ast> Visit<'ast> for Collect<'_> {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        let outer = self.testing;
        self.testing |= node.attrs.iter().any(|attribute| attribute.meta.require_list().is_ok_and(|list| list.path.is_ident("cfg") && list.tokens.to_string() == "test"));
        syn::visit::visit_item_mod(self, node);
        self.testing = outer;
    }

    fn visit_expr_match(&mut self, node: &'ast syn::ExprMatch) {
        if let [first, second] = node.arms.as_slice()
            && first.guard.is_none()
            && second.guard.is_none()
        {
            for (found, other) in [(first, second), (second, first)] {
                if blind(&other.pat) {
                    self.choice(node.match_token.span().start().line, (&found.pat, &found.body), &other.body);
                }
            }
        }
        syn::visit::visit_expr_match(self, node);
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        if let (syn::Expr::Let(choice), [syn::Stmt::Expr(found, None)], Some((_, other))) = (&*node.cond, node.then_branch.stmts.as_slice(), &node.else_branch) {
            self.choice(node.if_token.span().start().line, (&choice.pat, found), other);
        }
        syn::visit::visit_expr_if(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.signature(&node.vis, &node.sig);
        self.decides((&node.attrs, &node.vis), &node.sig, &node.block);
        self.within(true, |inner| syn::visit::visit_item_fn(inner, node));
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.signature(&node.vis, &node.sig);
        self.decides((&node.attrs, &node.vis), &node.sig, &node.block);
        self.within(true, |inner| syn::visit::visit_impl_item_fn(inner, node));
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.within(true, |inner| syn::visit::visit_trait_item_fn(inner, node));
    }

    fn visit_item_const(&mut self, node: &'ast syn::ItemConst) {
        self.within(false, |inner| syn::visit::visit_item_const(inner, node));
    }

    fn visit_expr_binary(&mut self, node: &'ast syn::ExprBinary) {
        if computes(&node.op) {
            self.calculation(node.span().start().line);
        }
        if matches!(node.op, syn::BinOp::Eq(_) | syn::BinOp::Ne(_)) {
            for side in [&node.left, &node.right] {
                if let Some(flag) = flag_test(side) {
                    self.visit_expr(&flag.left);
                    self.visit_expr(&flag.right);
                } else {
                    self.visit_expr(side);
                }
            }
        } else {
            syn::visit::visit_expr_binary(self, node);
        }
    }

    fn visit_item_use(&mut self, _: &'ast syn::ItemUse) {}

    fn visit_path(&mut self, node: &'ast syn::Path) {
        self.facts.paths.push((node.span().start().line, resolve(self.aliases, &path_text(node))));
        syn::visit::visit_path(self, node);
    }

    fn visit_item_static(&mut self, node: &'ast syn::ItemStatic) {
        let mut paths = TypePaths::default();
        paths.visit_type(&node.ty);
        let interior = paths.found.iter().any(|path| interior_path(&resolve(self.aliases, path), self.interior));
        if matches!(node.mutability, syn::StaticMutability::Mut(_)) || interior {
            self.facts.globals.push((node.span().start().line, Global::Process));
        }
        self.within(false, |inner| syn::visit::visit_item_static(inner, node));
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        let line = node.span().start().line;
        let name = resolve(self.aliases, &path_text(&node.path));
        if name.rsplit("::").next() == Some("thread_local") {
            self.facts.globals.push((line, Global::Thread));
        }
        self.facts.macros.push((line, name));
        // 中身は式の並び (`println!("{}", x)`・`vec![a, b]`・`vec![a; n]`) として読めれば、その式も見る。
        let comma = node.parse_body_with(Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated).map(|exprs| exprs.into_iter().collect::<Vec<_>>());
        let exprs = comma.or_else(|_| node.parse_body_with(Punctuated::<syn::Expr, syn::Token![;]>::parse_terminated).map(|exprs| exprs.into_iter().collect()));
        if let Ok(exprs) = exprs {
            for expr in &exprs { self.visit_expr(expr); }
        }
        syn::visit::visit_macro(self, node);
    }

    fn visit_item_foreign_mod(&mut self, node: &'ast syn::ItemForeignMod) {
        self.facts.foreign.push(node.span().start().line);
        syn::visit::visit_item_foreign_mod(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        if calculates(node) {
            self.calculation(node.method.span().start().line);
        }
        self.facts.methods.push((node.method.span().start().line, node.method.to_string()));
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// 値が無いときの代わりの値を選ぶ呼び出し。マクロの中と、関数として渡したもの (`Option::unwrap_or`) も見る。
/// `#[cfg(test)]` の付いた mod の中は見ない。
fn fallbacks(stream: TokenStream, out: &mut Vec<(usize, Fallback)>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    let texts: Vec<String> = trees.iter().map(|tree| if matches!(tree, TokenTree::Group(_)) { String::new() } else { tree.to_string() }).collect();
    let ends = |at: usize, wanted: &[&str]| texts.get(..at).is_some_and(|before| before.ends_with(&wanted.iter().map(|&text| text.to_owned()).collect::<Vec<_>>()));
    for (at, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Group(group) => {
                let line = group.span_open().start().line;
                match group.stream().into_iter().next() {
                    Some(TokenTree::Literal(name)) if ends(at, &["Absent", ":", ":", "Windows"]) => {
                        out.push((line, Fallback::Golden(name.to_string().trim_matches('"').to_owned())));
                    }
                    Some(_) | None => {}
                }
                if !in_test_mod(&trees, at) {
                    fallbacks(group.stream(), out);
                }
            }
            TokenTree::Ident(name) => {
                let line = name.span().start().line;
                let called = ends(at, &["."]) || ends(at, &[":", ":"]);
                if called && UNEXPLAINED.iter().any(|method| name == method) {
                    out.push((line, Fallback::Unexplained(name.to_string())));
                }
                if ["absent", "absent_default", "absent_with"].iter().any(|method| name == method) && ends(at, &[".", "ok", "", "."]) {
                    out.push((line, Fallback::Dropped));
                }
            }
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

/// `trees` の `at` 番目の括弧が、`#[cfg(test)] mod NAME { .. }` の中身か。
fn in_test_mod(trees: &[TokenTree], at: usize) -> bool {
    match trees.get(at.saturating_sub(4)..at) {
        Some([TokenTree::Punct(hash), TokenTree::Group(attribute), TokenTree::Ident(keyword), TokenTree::Ident(_)]) => {
            hash.as_char() == '#' && keyword == "mod" && attribute.stream().to_string().replace(' ', "") == "cfg(test)"
        }
        Some(_) | None => false,
    }
}

/// `text` の字句の列。読めなければ報告して `None`。
pub(crate) fn tokens(path: &str, text: &str, report: &mut Report) -> Option<TokenStream> {
    match TokenStream::from_str(text) {
        Ok(stream) => Some(stream),
        Err(error) => {
            report.add(path, error.span().start().line, format!("字句に読めない: {error}"));
            None
        }
    }
}

/// lint を黙らせる属性 (`#[allow(..)]`・`#![expect(..)]`・`#[cfg_attr(.., allow(..))]`) の行。
/// マクロの中の属性も見る。
pub(crate) fn silencing_attributes(stream: TokenStream, out: &mut Vec<usize>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    for (at, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                let next = trees.get(at.saturating_add(1));
                let body = match next {
                    Some(TokenTree::Punct(bang)) if bang.as_char() == '!' => trees.get(at.saturating_add(2)),
                    Some(_) | None => next,
                };
                if let Some(TokenTree::Group(group)) = body
                    && group.delimiter() == Delimiter::Bracket
                    && silences(group.stream())
                {
                    out.push(punct.span().start().line);
                }
            }
            TokenTree::Group(group) => silencing_attributes(group.stream(), out),
            TokenTree::Punct(_) | TokenTree::Ident(_) | TokenTree::Literal(_) => {}
        }
    }
}

/// 属性の中身が lint を黙らせるか。`cfg_attr` は、条件の後の属性のどれかが黙らせれば黙らせる。
fn silences(stream: TokenStream) -> bool {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    match trees.first() {
        Some(TokenTree::Ident(ident)) if ident == "allow" || ident == "expect" => true,
        Some(TokenTree::Ident(ident)) if ident == "cfg_attr" => match trees.get(1) {
            Some(TokenTree::Group(group)) => {
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                inner.split(|tree| matches!(tree, TokenTree::Punct(punct) if punct.as_char() == ',')).skip(1).any(|part| silences(part.iter().cloned().collect()))
            }
            Some(_) | None => false,
        },
        Some(_) | None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::Facts;

    /// 別名・マクロの引数・glob を通した道筋を解く。
    #[test]
    fn paths_are_resolved_through_aliases_macros_and_globs() {
        let read = |text: &str| Facts::read(text).unwrap().paths.into_iter().map(|(_, path)| path).collect::<Vec<_>>();
        assert!(read("use std as p; fn f() { p::fs::read(1); }").contains(&"std::fs::read".to_owned()));
        assert!(read("extern crate std as p; fn f() { p::env::args(); }").contains(&"std::env::args".to_owned()));
        assert!(read("fn f() { vec![std::fs::read(1)]; }").contains(&"std::fs::read".to_owned()));
        assert!(read("use std::{io::*, time::{Instant as I}};").contains(&"std::io::*".to_owned()));
    }
}
