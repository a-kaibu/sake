//! 比べる単位を、字句の列から作る。

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use syn::visit::Visit;

use super::{EXACT_TOKENS, FRAGMENT_TOKENS, RENAMED_TOKENS, SHAPED_TOKENS, TABLE_ELEMENTS};

/// 重複の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Exact,
    Renamed,
    Table,
    Fragment,
    Shaped,
}

impl Kind {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Kind::Exact => "exact",
            Kind::Renamed => "renamed",
            Kind::Table => "table",
            Kind::Fragment => "fragment",
            Kind::Shaped => "shaped",
        }
    }
}

/// 字句の列の指紋 (FNV-1a の 128 ビット)。列そのものは長く、全ての窓の分を持つと大きい。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key(u128);

impl Key {
    fn of(tokens: &[String]) -> Self {
        // 字句の切れ目は、字句の中に無いバイトで分ける。
        let bytes = tokens.iter().flat_map(|token| token.bytes().chain([0xFF]));
        Self(bytes.fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |hash, byte| (hash ^ u128::from(byte)).wrapping_mul(0x0100_0000_0000_0000_0000_013b)))
    }
}

/// 比べる単位一つ。
#[derive(Debug)]
pub(crate) struct Unit {
    pub(super) kind: Kind,
    /// 関数か表の名前 (型の中なら `型::名前`)。
    pub(super) name: String,
    pub(super) line: usize,
    pub(super) key: Key,
}

/// 字句の列 (括弧は開きと閉じの字句にする)。
fn flatten(stream: TokenStream, out: &mut Vec<String>) {
    for tree in stream {
        match tree {
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::None => ("", ""),
                };
                out.push(open.to_owned());
                flatten(group.stream(), out);
                out.push(close.to_owned());
            }
            TokenTree::Ident(ident) => out.push(ident.to_string()),
            TokenTree::Punct(punct) => out.push(punct.as_char().to_string()),
            TokenTree::Literal(literal) => out.push(literal.to_string()),
        }
    }
}

/// 扱わない使い方の列挙子 (`XCase::名前`) を一つの字句にする。列挙子は理由の文字列の代わりなので、文字列と同じ重さで比べる。
fn merge_cases(tokens: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut rest = tokens.into_iter().peekable();
    while let Some(token) = rest.next() {
        if token.ends_with("Case") && rest.peek().is_some_and(|next| next == ":") {
            let mut path = token;
            while rest.peek().is_some_and(|next| next == ":") {
                path.push_str(&rest.next().unwrap_or_default());
            }
            if let Some(variant) = rest.next() {
                path.push_str(&variant);
            }
            out.push(path);
        } else {
            out.push(token);
        }
    }
    out
}

/// 関数の中で束ねた局所の名前。
#[derive(Default)]
struct Bound {
    pub(super) names: BTreeSet<String>,
}

impl<'ast> Visit<'ast> for Bound {
    fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
        self.names.insert(pat.ident.to_string());
        syn::visit::visit_pat_ident(self, pat);
    }

    // 入れ子の関数は別の単位として比べる。
    fn visit_item_fn(&mut self, _item: &'ast syn::ItemFn) {}
}

/// 関数の比べる形: 名前・属性・可視性を除いた署名と本体。
fn function_units(name: String, line: usize, sig: &syn::Signature, block: &syn::Block, out: &mut Vec<Unit>) {
    let mut sig = sig.clone();
    sig.ident = syn::Ident::new("_", sig.ident.span());
    let mut tokens = sig.to_token_stream();
    tokens.extend(block.to_token_stream());
    let mut exact = Vec::new();
    flatten(tokens, &mut exact);
    let exact = merge_cases(exact);
    let mut bound = Bound::default();
    bound.visit_signature(&sig);
    bound.visit_block(block);
    let mut numbers: BTreeMap<&str, usize> = BTreeMap::new();
    let renamed: Vec<String> = exact
        .iter()
        .map(|token| {
            if bound.names.contains(token) {
                let next = numbers.len();
                format!("${}", numbers.entry(token.as_str()).or_insert(next))
            } else {
                token.clone()
            }
        })
        .collect();
    if renamed.len() >= RENAMED_TOKENS && renamed != exact {
        out.push(Unit { kind: Kind::Renamed, name: name.clone(), line, key: Key::of(&renamed) });
    }
    fragments(&name, block, &bound.names, out);
    if exact.len() >= EXACT_TOKENS {
        out.push(Unit { kind: Kind::Exact, name, line, key: Key::of(&exact) });
    }
}

/// 関数の中の全ての塊の、続いた文の並び (最短で [`FRAGMENT_TOKENS`] 個の字句に届くもの)。
fn fragments(name: &str, block: &syn::Block, bound: &BTreeSet<String>, out: &mut Vec<Unit>) {
    #[derive(Default)]
    struct Blocks<'ast> {
        found: Vec<&'ast syn::Block>,
    }
    impl<'ast> Visit<'ast> for Blocks<'ast> {
        fn visit_block(&mut self, block: &'ast syn::Block) {
            self.found.push(block);
            syn::visit::visit_block(self, block);
        }
        fn visit_item_fn(&mut self, _item: &'ast syn::ItemFn) {}
    }
    let mut blocks = Blocks::default();
    blocks.visit_block(block);
    for block in blocks.found {
        let statements: Vec<(usize, Vec<String>)> = block
            .stmts
            .iter()
            .map(|stmt| {
                let mut tokens = Vec::new();
                flatten(stmt.to_token_stream(), &mut tokens);
                (stmt_line(stmt), merge_cases(tokens))
            })
            .collect();
        for (start, (line, _)) in statements.iter().enumerate() {
            let mut key = Vec::new();
            for (_, tokens) in statements.iter().skip(start) {
                key.extend(tokens.iter().cloned());
                if key.len() >= FRAGMENT_TOKENS {
                    break;
                }
            }
            // 塊の全体 (関数の本体そのもの) は関数として比べる。
            if key.len() >= FRAGMENT_TOKENS {
                out.push(Unit { kind: Kind::Fragment, name: name.to_owned(), line: *line, key: Key::of(&key) });
            }
            let mut shaped = Vec::new();
            let mut numbers: BTreeMap<&str, usize> = BTreeMap::new();
            for (_, tokens) in statements.iter().skip(start) {
                for token in tokens {
                    let token = shape(token, bound, &mut numbers);
                    // 値を並べただけの表 (機械語の列など) は一つの字句にする: 表は値で比べる (table)。
                    if token == "$lit" && shaped.ends_with(&["$lit".to_owned(), ",".to_owned()]) {
                        shaped.pop();
                        continue;
                    }
                    shaped.push(token);
                }
                if shaped.len() >= SHAPED_TOKENS {
                    break;
                }
            }
            if shaped.len() >= SHAPED_TOKENS {
                out.push(Unit { kind: Kind::Shaped, name: name.to_owned(), line: *line, key: Key::of(&shaped) });
            }
        }
    }
}

/// 局所の名前を出てきた順の番号に、字句の値 (数・文字列) を一つの字句にする。
fn shape<'t>(token: &'t str, bound: &BTreeSet<String>, numbers: &mut BTreeMap<&'t str, usize>) -> String {
    if bound.contains(token) {
        let next = numbers.len();
        return format!("${}", numbers.entry(token).or_insert(next));
    }
    match token.chars().next() {
        Some(first) if first.is_ascii_digit() || first == '"' || first == '\'' || token.starts_with("b\"") || token.starts_with("b'") || token.starts_with("r#\"") || token.starts_with("r\"") => "$lit".to_owned(),
        _ => token.to_owned(),
    }
}

/// 文の始まりの行。
fn stmt_line(stmt: &syn::Stmt) -> usize {
    stmt.to_token_stream().into_iter().next().map_or(0, |tree| tree.span().start().line)
}

/// 一つのファイルの単位。
pub(crate) fn units(file: &syn::File) -> Vec<Unit> {
    let mut collect = Collect::default();
    collect.visit_file(file);
    collect.units
}

/// 一つのファイルの単位を集める途中。
#[derive(Default)]
struct Collect {
    /// いまの impl・trait の型の名前。
    owner: Vec<String>,
    units: Vec<Unit>,
}

impl Collect {
    fn named(&self, name: &syn::Ident) -> String {
        match self.owner.last() {
            Some(owner) => format!("{owner}::{name}"),
            None => name.to_string(),
        }
    }

    fn function(&mut self, sig: &syn::Signature, block: &syn::Block) {
        function_units(self.named(&sig.ident), sig.ident.span().start().line, sig, block, &mut self.units);
    }

    fn table(&mut self, name: &syn::Ident, expr: &syn::Expr) {
        let syn::Expr::Array(array) = expr else { return };
        if array.elems.len() < TABLE_ELEMENTS {
            return;
        }
        let mut key = Vec::new();
        flatten(array.to_token_stream(), &mut key);
        self.units.push(Unit { kind: Kind::Table, name: self.named(name), line: name.span().start().line, key: Key::of(&key) });
    }
}

impl<'ast> Visit<'ast> for Collect {
    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        self.function(&item.sig, &item.block);
        syn::visit::visit_item_fn(self, item);
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        self.function(&item.sig, &item.block);
        syn::visit::visit_impl_item_fn(self, item);
    }

    fn visit_trait_item_fn(&mut self, item: &'ast syn::TraitItemFn) {
        if let Some(block) = &item.default {
            self.function(&item.sig, block);
        }
        syn::visit::visit_trait_item_fn(self, item);
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        let mut name = Vec::new();
        flatten(item.self_ty.to_token_stream(), &mut name);
        self.owner.push(name.concat());
        syn::visit::visit_item_impl(self, item);
        self.owner.pop();
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        self.owner.push(item.ident.to_string());
        syn::visit::visit_item_trait(self, item);
        self.owner.pop();
    }

    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.table(&item.ident, &item.expr);
        syn::visit::visit_item_const(self, item);
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        self.table(&item.ident, &item.expr);
        syn::visit::visit_item_static(self, item);
    }
}
