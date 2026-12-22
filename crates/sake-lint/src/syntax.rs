//! 構文木と字句の列で見る、ファイルの事実 (レビュー c874c9f §2)。
//!
//! 行の文字列で探すと、コメントの中の語を書いた事として数え、別名 (`use std as platform`)、
//! マクロ (`println!`)、行をまたぐ宣言 (型を次の行に書いた static)、条件付きの属性
//! (`cfg_attr(.., allow(..))`) を見落とす。ここでは syn の構文木と proc-macro2 の字句の列から、
//! 別名を解いた道筋・呼んだマクロ・可変な大域の状態・lint を黙らせる属性・語 (識別子) を集める。

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::Report;

/// 内部可変の型の名前 (`Atomic` で始まる名前も)。
const INTERIOR: [&str; 9] = ["Mutex", "RwLock", "Cell", "RefCell", "UnsafeCell", "OnceLock", "LazyLock", "OnceCell", "LazyCell"];

/// 可変な大域の状態の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Global {
    /// プロセスの全てのスレッドが共有する (static mut、内部可変の型の static)。並べて走る試験が互いに見る。
    Process,
    /// スレッドごと (thread_local!)。
    Thread,
}

/// 一つのファイルの事実。行は 1 始まり。
#[derive(Default)]
pub struct Facts {
    /// 別名を解いた道筋 (`platform::fs::read` は `use std as platform` の下で `std::fs::read`)。
    /// use の木の葉と、glob (`std::io::*`) も含む。
    pub paths: Vec<(usize, String)>,
    /// 呼んだマクロの、別名を解いた道筋。
    pub macros: Vec<(usize, String)>,
    /// 可変な大域の状態 (static mut、内部可変の型の static、thread_local!) の行と種類。
    pub globals: Vec<(usize, Global)>,
    /// 呼んだ関数とメソッドの名前 (最後の区切り)。
    pub calls: BTreeSet<String>,
    /// 呼んだメソッドの行と名前。
    pub methods: Vec<(usize, String)>,
    /// 外の関数の宣言 (`extern "C" { .. }`) の行。
    pub foreign: Vec<usize>,
}

impl Facts {
    /// 構文木 `file` の事実。
    pub(crate) fn of(file: &syn::File) -> Facts {
        let mut names = Names::default();
        names.visit_file(file);
        let aliases = names.resolved();
        let interior = interior_types(&names.types, &aliases);
        let mut collect = Collect { aliases: &aliases, interior: &interior, facts: Facts::default() };
        collect.facts.paths.extend(names.leaves.iter().map(|(line, path)| (*line, resolve(&aliases, path))));
        collect.visit_file(file);
        collect.facts
    }
}

/// `text` の事実。読めなければ報告して `None`。
pub fn facts(path: &str, text: &str, report: &mut Report) -> Option<std::rc::Rc<Facts>> {
    match report.facts(text) {
        Ok(facts) => Some(facts),
        Err(error) => {
            report.add(path, error.span().start().line, format!("構文木に読めない: {error}"));
            None
        }
    }
}

/// 道筋 `path` が `pattern` (区切りごと) の下にあるか。glob (`std::io::*`) は、`pattern` をその中に持てば下にある。
pub fn reaches(path: &str, pattern: &str) -> bool {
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
    facts: Facts,
}

impl<'ast> Visit<'ast> for Collect<'_> {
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
        syn::visit::visit_item_static(self, node);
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

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*node.func
            && let Some(last) = path.path.segments.last()
        {
            self.facts.calls.insert(last.ident.to_string());
        }
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_item_foreign_mod(&mut self, node: &'ast syn::ItemForeignMod) {
        self.facts.foreign.push(node.span().start().line);
        syn::visit::visit_item_foreign_mod(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        self.facts.calls.insert(node.method.to_string());
        self.facts.methods.push((node.method.span().start().line, node.method.to_string()));
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// `text` の字句の列。読めなければ報告して `None`。
pub fn tokens(path: &str, text: &str, report: &mut Report) -> Option<TokenStream> {
    match TokenStream::from_str(text) {
        Ok(stream) => Some(stream),
        Err(error) => {
            report.add(path, error.span().start().line, format!("字句に読めない: {error}"));
            None
        }
    }
}

/// 字句の列の識別子 (コメントと文字列の中身は含まない) と行。
pub fn words(stream: TokenStream, out: &mut Vec<(usize, String)>) {
    for tree in stream {
        match tree {
            TokenTree::Ident(ident) => out.push((ident.span().start().line, ident.to_string())),
            TokenTree::Group(group) => words(group.stream(), out),
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

/// lint を黙らせる属性 (`#[allow(..)]`・`#![expect(..)]`・`#[cfg_attr(.., allow(..))]`) の行。
/// マクロの中の属性も見る。
pub fn silencing_attributes(stream: TokenStream, out: &mut Vec<usize>) {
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

/// 関数 (自由関数・impl の中・trait の宣言と既定の本体) の、引数の型と、本体が呼ぶ関数とメソッドの名前。
pub struct Function {
    /// 引数の型 (字句を空白でつないだ形、`& mut Windows`)。`self` は含まない。
    pub inputs: Vec<String>,
    /// 返す型 (字句を空白でつないだ形。返さなければ空)。
    pub output: String,
    /// 本体が呼ぶ関数とメソッドの名前 (コメントの中の語は含まない)。
    pub calls: BTreeSet<String>,
}

/// `text` の、名前 `name` の関数 (同じ名前が複数あれば全て)。読めなければ報告して空。
pub fn functions(path: &str, text: &str, name: &str, report: &mut Report) -> Vec<Function> {
    let file = match report.parsed(text) {
        Ok(file) => file,
        Err(error) => {
            report.add(path, error.span().start().line, format!("構文木に読めない: {error}"));
            return Vec::new();
        }
    };
    let mut find = Functions { name, found: Vec::new() };
    find.visit_file(&file);
    find.found
}

/// 名前で関数を探す。
struct Functions<'a> {
    name: &'a str,
    found: Vec<Function>,
}

impl Functions<'_> {
    fn add(&mut self, sig: &syn::Signature, body: Option<&syn::Block>) {
        if sig.ident != self.name {
            return;
        }
        let inputs = sig.inputs.iter().filter_map(|input| if let syn::FnArg::Typed(typed) = input { Some(quote::ToTokens::to_token_stream(&*typed.ty).to_string()) } else { None }).collect();
        let empty = BTreeMap::new();
        let interior = BTreeSet::new();
        let mut collect = Collect { aliases: &empty, interior: &interior, facts: Facts::default() };
        if let Some(body) = body {
            collect.visit_block(body);
        }
        let output = if let syn::ReturnType::Type(_, ty) = &sig.output { quote::ToTokens::to_token_stream(&**ty).to_string() } else { String::new() };
        self.found.push(Function { inputs, output, calls: collect.facts.calls });
    }
}

impl<'ast> Visit<'ast> for Functions<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.add(&node.sig, Some(&node.block));
        syn::visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.add(&node.sig, Some(&node.block));
        syn::visit::visit_impl_item_fn(self, node);
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.add(&node.sig, node.default.as_ref());
        syn::visit::visit_trait_item_fn(self, node);
    }
}
