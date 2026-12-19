//! 熱い経路 (ゲストの命令・ブロックの呼び出し・メモリのアクセス・音声の callback ごとに走る関数) は、
//! 確保・複製・動的な呼び出し・ロック・待ち・書き出しを書かない。
//!
//! 熱い経路の関数は台帳 docs/hot-paths.toml に並ぶ (ファイルと関数の名前、なぜ熱いか)。関数の名前を
//! 省けば、そのファイルの全ての関数。構文木で見るので、コメントや文字列の中の語は数えない。ここで見るのは
//! 書いた形で分かるもの (確保するマクロ・メソッド・関数、`dyn` の型) で、書いた形で分からない確保
//! (`BTreeMap::insert` など) は数のゲート (sake-bench、docs/perf-counts/ の確保の数) が見る。

use serde::Deserialize;
use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::doc;
use crate::{Repo, Report, Rule};

/// 台帳。
pub(crate) const HOT_TOML: &str = "docs/hot-paths.toml";

/// 確保する・書き出すマクロ。
const MACROS: [&str; 7] = ["vec", "format", "println", "eprintln", "print", "eprint", "dbg"];
/// 確保・複製するか、ロックを取るメソッド。
const METHODS: [&str; 12] = ["to_vec", "to_owned", "to_string", "clone", "collect", "into_boxed_slice", "into_owned", "concat", "join", "repeat", "lock", "try_lock"];
/// 確保するか待つ関数 (道筋の最後の二つの区切り、または最後の区切り)。
const CALLS: [&str; 13] = ["Vec::with_capacity", "Vec::from", "Box::new", "Box::from", "String::from", "String::with_capacity", "Rc::new", "Arc::new", "Rc::clone", "Arc::clone", "Mutex::new", "sleep", "yield_now"];

/// 台帳の一つの項目。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Path {
    /// ファイル。
    file: String,
    /// 関数の名前 (省けば、そのファイルの全ての関数)。
    functions: Option<Vec<String>>,
    /// なぜ熱いか。
    why: String,
}

/// 台帳の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    path: Vec<doc::Spanned<Path>>,
}

/// 一つの関数の本体と型で見つけた、熱い経路に書かないもの (行と、何か)。
#[derive(Default)]
struct Finds {
    found: Vec<(usize, String)>,
}

impl<'ast> Visit<'ast> for Finds {
    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        if let Some(last) = node.path.segments.last()
            && MACROS.contains(&last.ident.to_string().as_str())
        {
            self.found.push((node.span().start().line, format!("{}! (確保か書き出し)", last.ident)));
        }
        syn::visit::visit_macro(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let name = node.method.to_string();
        if METHODS.contains(&name.as_str()) {
            self.found.push((node.method.span().start().line, format!(".{name}() (確保・複製かロック)")));
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*node.func {
            let names: Vec<String> = path.path.segments.iter().map(|segment| segment.ident.to_string()).collect();
            let last = names.last().cloned().unwrap_or_default();
            let pair = names.len().checked_sub(2).and_then(|at| names.get(at..)).map_or_default(|pair| pair.join("::"));
            if CALLS.contains(&pair.as_str()) || CALLS.contains(&last.as_str()) {
                let shown = if pair.is_empty() { last } else { pair };
                self.found.push((path.span().start().line, format!("{shown} (確保か待ち)")));
            }
        }
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_type_trait_object(&mut self, node: &'ast syn::TypeTraitObject) {
        self.found.push((node.span().start().line, "dyn (動的な呼び出し。型の引数で静的に呼ぶ)".to_owned()));
        syn::visit::visit_type_trait_object(self, node);
    }
}

/// 名前で関数を探して確かめる。
struct Functions<'a> {
    /// 確かめる名前 (`None` なら全て)。
    wanted: Option<&'a [String]>,
    /// 見つけた名前。
    seen: Vec<String>,
    /// 書かないものと、それを書いた関数。
    found: Vec<(usize, String, String)>,
}

impl Functions<'_> {
    fn check(&mut self, sig: &syn::Signature, body: &syn::Block) {
        let name = sig.ident.to_string();
        if self.wanted.is_some_and(|wanted| !wanted.contains(&name)) {
            return;
        }
        let mut finds = Finds::default();
        finds.visit_signature(sig);
        finds.visit_block(body);
        self.found.extend(finds.found.into_iter().map(|(line, what)| (line, name.clone(), what)));
        self.seen.push(name);
    }
}

impl<'ast> Visit<'ast> for Functions<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.check(&node.sig, &node.block);
        syn::visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.check(&node.sig, &node.block);
        syn::visit::visit_impl_item_fn(self, node);
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        if let Some(body) = &node.default {
            self.check(&node.sig, body);
        }
        syn::visit::visit_trait_item_fn(self, node);
    }
}

/// 熱い経路の関数は確保・複製・動的な呼び出し・ロック・待ち・書き出しを書かず、台帳の関数は実在する。
pub fn hot_paths(repo: &Repo, report: &mut Report) {
    let Some(ledger) = doc::load::<Ledger>(repo, HOT_TOML, report) else { return };
    if ledger.value.path.is_empty() {
        report.add(HOT_TOML, 1, "熱い経路が一つも無い");
    }
    for spanned in &ledger.value.path {
        let at = ledger.line(spanned);
        let path = spanned.get_ref();
        if path.why.trim().is_empty() {
            report.add(HOT_TOML, at, format!("{} が熱い理由 (why) が空", path.file));
        }
        if !repo.has(&path.file) {
            report.add(HOT_TOML, at, format!("{} が無い", path.file));
            continue;
        }
        let file = match report.parsed(repo.text(&path.file)) {
            Ok(file) => file,
            Err(error) => {
                report.add(&path.file, error.span().start().line, format!("構文木に読めない: {error}"));
                continue;
            }
        };
        let mut functions = Functions { wanted: path.functions.as_deref(), seen: Vec::new(), found: Vec::new() };
        functions.visit_file(&file);
        for wanted in path.functions.iter().flatten() {
            if !functions.seen.contains(wanted) {
                report.add(HOT_TOML, at, format!("{} に熱い経路の関数 {wanted} が無い (台帳が古い)", path.file));
            }
        }
        if functions.seen.is_empty() {
            report.add(HOT_TOML, at, format!("{} に関数が無い", path.file));
        }
        for (line, name, what) in functions.found {
            report.add(&path.file, line, format!("熱い経路の {name} が {what} を書く ({HOT_TOML})"));
        }
    }
}

/// 自己試験: 熱い経路の演算の答えで確保する。
fn allocating_helper(repo: &mut Repo) {
    repo.append("crates/sake-wasm/src/helpers.rs", "\nfn spill(args: &[i32]) -> usize { args.to_vec().len() }\n");
}

/// 自己試験: wasmi の演算の口で書式つきの文字列を作る。
fn formatting_answer(repo: &mut Repo) {
    repo.edit("crates/sake-wasmi/src/lib.rs", |text| text.replacen("    let mut out = [0i32; R];", &["    let _name = format!(\"{", "import:?}\");\n    let mut out = [0i32; R];"].concat(), 1));
}

/// 自己試験: 翻訳の統括の実行で計測器を動的に呼ぶ。
fn dynamic_meter(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/dispatch.rs", |text| text.replacen("budget: u64, meter: &mut R) -> Result<Ran, Broken<E::Error>>", "budget: u64, meter: &mut dyn Meter) -> Result<Ran, Broken<E::Error>>", 1));
}

/// 自己試験: 音声の callback で複製する。
fn copying_pull(repo: &mut Repo) {
    repo.edit("crates/sake/src/svc/audio.rs", |text| text.replacen("        let mut missing = 0usize;", "        let mut missing = 0usize;\n        let _copy = out.to_vec();", 1));
}

/// 自己試験: 表の写しで箱に入れる。
fn boxed_copy(repo: &mut Repo) {
    repo.edit("crates/sake/src/mem/table.rs", |text| text.replacen("        let entries = self.tlb.entries();", "        let entries = self.tlb.entries();\n        let _held = Box::new(entries.len());", 1));
}

/// 自己試験: 台帳が無くなった関数を指す。
fn stale_entry(repo: &mut Repo) {
    repo.edit("crates/sake-wasmi/src/lib.rs", |text| text.replacen("fn suspend(", "fn suspended(", 1).replacen("suspend(true, addr, len)", "suspended(true, addr, len)", 1).replacen("suspend(false, addr, len)", "suspended(false, addr, len)", 1));
}

/// 自己試験: V8 の受け口で計測器のように動的に呼ぶ。
fn dynamic_export(repo: &mut Repo) {
    repo.edit("crates/sake-node/src/engine.rs", |text| text.replacen("pub fn load_word(addr: u32, len: u32) -> i64 {", "pub fn load_word(addr: u32, len: u32) -> i64 {\n    let _seen: Option<&dyn core::fmt::Debug> = None;", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "hot-path",
    kind: crate::Kind::Structure,
    about: "熱い経路 (docs/hot-paths.toml の関数) は確保・複製・動的な呼び出し (dyn)・ロック・待ち・書き出しを書かない。台帳の関数は実在する",
    check: hot_paths,
    breaks: &[allocating_helper, formatting_answer, dynamic_meter, copying_pull, boxed_copy, stale_entry, dynamic_export],
};
