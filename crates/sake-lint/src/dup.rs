//! 重複の検出 (DRY): 同じ処理を二か所に書いたものを見つける。
//!
//! リポジトリの全ての Rust のコード (crates/・checks/・fuzz/。試験も含む) を構文木として読み、
//! 次の単位を比べる。
//!
//! - 関数 (自由な関数、メソッド、trait の既定の実装、入れ子の関数): 名前・属性・doc・可視性を
//!   除いた字句の列が同じで、[`EXACT_TOKENS`] 個以上の字句を持つもの (`exact`)。
//! - 局所の名前 (引数と let・for・match などで束ねた名前) だけが違う関数: 束ねた名前を出てきた
//!   順の番号に置き換えた字句の列が同じで、[`RENAMED_TOKENS`] 個以上のもの (`renamed`)。
//! - 文の並び: 関数の中の続いた文で、合わせて [`FRAGMENT_TOKENS`] 個以上の字句を持ち、同じもの
//!   (`fragment`)。場所は文を含む関数で数え、同じ関数の組の並びは一つの重複として報告する。
//! - 表: const・static の配列で、[`TABLE_ELEMENTS`] 個以上の要素を持ち、要素の列が同じもの (`table`)。
//! - 形の同じ文の並び: 続いた文の [`SHAPED_TOKENS`] 個以上の字句で、局所の名前を出てきた順の番号に、
//!   字句の値 (数・文字列) を一つの印に置き換えると同じもの (`shaped`)。値の並ぶだけの表は値の列を
//!   一つにまとめてから比べるので、別の表どうしは同じ形にならない。他の種類が同じ場所を報告していれば
//!   報告しない。
//!
//! 道具が書き出すファイル ([`GENERATED`]) は読まない。並ぶ形は元のデータの形で、手で共通にするものではない。
//!
//! 意図した写し (独立に書いた参照実装など) は docs/dup-known.tsv に、種類・場所・理由を書く。
//! 表に無い重複も、もう重複していない表の行も違反にする。

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report};

/// 意図した写しの表。
pub(crate) const KNOWN: &str = "docs/dup-known.tsv";
/// 同じとみなす関数の字句の数の下限。
pub(crate) const EXACT_TOKENS: usize = 40;
/// 局所の名前だけが違う関数の字句の数の下限。
pub(crate) const RENAMED_TOKENS: usize = 60;
/// 同じとみなす、続いた文の並びの字句の数の下限。
pub(crate) const FRAGMENT_TOKENS: usize = 50;
/// 同じとみなす表の要素の数の下限。
pub(crate) const TABLE_ELEMENTS: usize = 8;
/// 局所の名前と字句の値だけが違う、続いた文の並びの字句の数の下限。
pub(crate) const SHAPED_TOKENS: usize = 60;
/// 道具 (checks/arm64-oracle/isla.sh) が書き出すファイル。
const GENERATED: &str = "crates/sake-arm64/src/proofs/spec.rs";

/// 重複の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Exact,
    Renamed,
    Table,
    Fragment,
    Shaped,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Kind::Exact => "exact",
            Kind::Renamed => "renamed",
            Kind::Table => "table",
            Kind::Fragment => "fragment",
            Kind::Shaped => "shaped",
        }
    }
}

/// 比べる単位一つ。
struct Unit {
    kind: Kind,
    /// `パス#名前`。
    site: String,
    line: usize,
    key: Vec<String>,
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
    names: BTreeSet<String>,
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
fn function_units(site: String, line: usize, sig: &syn::Signature, block: &syn::Block, out: &mut Vec<Unit>) {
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
        out.push(Unit { kind: Kind::Renamed, site: site.clone(), line, key: renamed });
    }
    fragments(&site, block, &bound.names, out);
    if exact.len() >= EXACT_TOKENS {
        out.push(Unit { kind: Kind::Exact, site, line, key: exact });
    }
}

/// 関数の中の全ての塊の、続いた文の並び (最短で [`FRAGMENT_TOKENS`] 個の字句に届くもの)。
fn fragments(site: &str, block: &syn::Block, bound: &BTreeSet<String>, out: &mut Vec<Unit>) {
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
                out.push(Unit { kind: Kind::Fragment, site: site.to_owned(), line: *line, key });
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
                out.push(Unit { kind: Kind::Shaped, site: site.to_owned(), line: *line, key: shaped });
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

/// 一つのファイルの単位を集める。
struct Collect<'p> {
    path: &'p str,
    /// いまの impl・trait の型の名前。
    owner: Vec<String>,
    units: Vec<Unit>,
}

impl Collect<'_> {
    fn site(&self, name: &str) -> String {
        match self.owner.last() {
            Some(owner) => format!("{}#{owner}::{name}", self.path),
            None => format!("{}#{name}", self.path),
        }
    }

    fn function(&mut self, sig: &syn::Signature, block: &syn::Block) {
        let site = self.site(&sig.ident.to_string());
        function_units(site, sig.ident.span().start().line, sig, block, &mut self.units);
    }

    fn table(&mut self, name: &syn::Ident, expr: &syn::Expr) {
        let syn::Expr::Array(array) = expr else { return };
        if array.elems.len() < TABLE_ELEMENTS {
            return;
        }
        let mut key = Vec::new();
        flatten(array.to_token_stream(), &mut key);
        let site = self.site(&name.to_string());
        self.units.push(Unit { kind: Kind::Table, site, line: name.span().start().line, key });
    }
}

impl<'ast> Visit<'ast> for Collect<'_> {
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

/// 同じ形の場所と、その行。
type Sites = Vec<(String, usize)>;

/// 重複の組: 種類と、同じ形の場所 (並べた順)。
type Group = (Kind, Sites);

/// リポジトリの重複の組。
fn groups(repo: &Repo, report: &mut Report) -> Vec<Group> {
    let mut units = Vec::new();
    for (path, text) in repo.rust().filter(|(path, _)| *path != GENERATED) {
        match syn::parse_file(text) {
            Ok(file) => {
                let mut collect = Collect { path, owner: Vec::new(), units: Vec::new() };
                collect.visit_file(&file);
                units.append(&mut collect.units);
            }
            Err(error) => report.add(path, error.span().start().line, format!("Rust として読めない: {error}")),
        }
    }
    let mut same: BTreeMap<(Kind, Vec<String>), Sites> = BTreeMap::new();
    for unit in units {
        same.entry((unit.kind, unit.key)).or_default().push((unit.site, unit.line));
    }
    let mut found: Vec<Group> = Vec::new();
    for ((kind, _), sites) in same {
        if sites.len() < 2 {
            continue;
        }
        // 一つの長い同じ並びは多くの窓で見つかるので、同じ関数の組は一つにまとめる。
        if matches!(kind, Kind::Fragment | Kind::Shaped) && found.iter().any(|(known, known_sites)| *known == kind && names(known_sites) == names(&sites)) {
            continue;
        }
        found.push((kind, sites));
    }
    // 同じ場所の組が関数として見つかったなら、renamed・fragment では数えない。
    let of = |wanted: &[Kind]| -> BTreeSet<Vec<String>> { found.iter().filter(|(kind, _)| wanted.contains(kind)).map(|(_, sites)| dedup(names(sites))).collect() };
    let exact = of(&[Kind::Exact]);
    let whole = of(&[Kind::Exact, Kind::Renamed]);
    let fragment = of(&[Kind::Fragment]);
    found.retain(|(kind, sites)| match kind {
        Kind::Renamed => !exact.contains(&dedup(names(sites))),
        Kind::Fragment => !whole.contains(&dedup(names(sites))),
        Kind::Shaped => !whole.contains(&dedup(names(sites))) && !fragment.contains(&dedup(names(sites))),
        Kind::Exact | Kind::Table => true,
    });
    found.sort_by_key(|(kind, sites)| (*kind, names(sites)));
    found
}

fn dedup(mut names: Vec<String>) -> Vec<String> {
    names.dedup();
    names
}

fn names(sites: &[(String, usize)]) -> Vec<String> {
    let mut names: Vec<String> = sites.iter().map(|(site, _)| site.clone()).collect();
    names.sort();
    names
}

/// 表の行: 種類、場所 (空白で区切る)、理由。
fn known(repo: &Repo, report: &mut Report) -> Vec<(usize, String, Vec<String>)> {
    let mut rows = Vec::new();
    for (at, line) in repo.text(KNOWN).lines().enumerate() {
        let at = at.saturating_add(1);
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        match columns.as_slice() {
            [kind, sites, why] if !why.trim().is_empty() => {
                let mut sites: Vec<String> = sites.split(' ').filter(|site| !site.is_empty()).map(str::to_owned).collect();
                sites.sort();
                rows.push((at, (*kind).to_owned(), sites));
            }
            _ => report.add(KNOWN, at, "行は「種類<TAB>場所 場所 ...<TAB>理由」の形で、理由を書く"),
        }
    }
    rows
}

/// 同じ処理を二か所に書いていない (意図した写しは docs/dup-known.tsv に理由つきである)。
pub(crate) fn dup(repo: &Repo, report: &mut Report) {
    let rows = known(repo, report);
    let found = groups(repo, report);
    for (kind, sites) in &found {
        let listed = names(sites);
        if rows.iter().any(|(_, known_kind, known_sites)| known_kind == kind.name() && *known_sites == listed) {
            continue;
        }
        let Some((first, line)) = sites.first() else { continue };
        let path = first.split('#').next().unwrap_or(first);
        let at: Vec<String> = sites.iter().map(|(site, line)| format!("{site}:{line}")).collect();
        report.add(path, *line, format!("重複 ({}): {} が同じ形。共通にするか、意図した写しなら {KNOWN} に理由を書く", kind.name(), at.join(", ")));
    }
    for (at, kind, sites) in &rows {
        if !found.iter().any(|(found_kind, found_sites)| found_kind.name() == kind && names(found_sites) == *sites) {
            report.add(KNOWN, *at, format!("{kind} の {} はもう重複していない (行を消す)", sites.join(" ")));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::{found, sample};
    use crate::Report;

    /// 関数 `name`。局所の名前は `local`、中の値は `value`。前に別の文 `before` を置く。
    fn function(name: &str, local: &str, value: &str, before: &str) -> String {
        let steps = ["one", "two", "three", "four", "five", "six"].map(|step| format!("    {local} = {step}({local}, {value})?.checked_mul(other).ok_or(Lost)?;\n")).concat();
        format!("fn {name}(mut {local}: u32) -> Result<u32, Lost> {{\n{before}{steps}    Ok({local})\n}}\n")
    }

    /// 二つのファイルの間に見つけた重複の種類と、場所の数。
    fn kinds(first: &str, second: &str) -> Vec<(&'static str, usize)> {
        let repo = sample(&[("crates/a/src/lib.rs", first), ("crates/b/src/lib.rs", second)]);
        super::groups(&repo, &mut Report::new("dup")).into_iter().map(|(kind, sites)| (kind.name(), sites.len())).collect()
    }

    #[test]
    fn each_kind_of_copy_is_found_once() {
        let source = function("a", "x", "1", "");
        let table = |name: &str| format!("const {name}: [u8; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 9];");
        let copies = [
            ("exact", source.clone(), function("b", "x", "1", "")),
            ("renamed", source.clone(), function("b", "y", "1", "")),
            ("fragment", source.clone(), function("b", "x", "1", "    start();\n")),
            ("shaped", source, function("b", "y", "2", "    start();\n")),
            ("table", table("A"), table("B")),
        ];
        for (kind, first, second) in &copies {
            assert_eq!(kinds(first, second), [(*kind, 2)]);
        }
        assert_eq!(kinds(&copies[0].1, "fn b() {}"), []);
    }

    #[test]
    fn a_listed_copy_needs_a_reason_and_must_still_be_a_copy() {
        let (a, b) = (function("a", "x", "1", ""), function("b", "x", "1", ""));
        let with = |rows: &str| found("dup", &[("crates/a/src/lib.rs", &a), ("crates/b/src/lib.rs", &b), ("docs/dup-known.tsv", rows)]);
        let row = "exact\tcrates/a/src/lib.rs#a crates/b/src/lib.rs#b\t";
        assert_eq!(with(&format!("{row}why\n")), [""; 0]);
        assert_eq!(with(&format!("{row}\n")), ["docs/dup-known.tsv:1", "crates/a/src/lib.rs:1"]);
        assert_eq!(with(&format!("{row}why\nexact\tx#a y#b\twhy\n")), ["docs/dup-known.tsv:2"]);
    }
}
