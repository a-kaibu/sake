//! sake の設計上の規則を、後戻りしないように機械で確かめる。
//!
//! 規則は [`RULES`] に並ぶ。どの規則も、実際のリポジトリを一か所だけ壊す操作 (`breaks`) を
//! 持ち、自己試験はその壊れ方を規則が検出することを確かめる (`tests.rs`)。
//!
//! 型や API で防げる誤りはそちらで防ぐ。ここにあるのは、型では表せない約束である:
//! 依存の向き、kome の固定、lint を緩めないこと、書いて済ませないこと、台帳と実装の一致。
//!
//! 規則は種類 ([`Kind`]) を名乗る: 構造 (`Structure`) か台帳 (`Ledger`)。実装の特定の行を文字列で固定する
//! 規則 (Pin) は、意味を試験が確かめているのに書き方を二重に縛り、書き直すたびに規則と自己試験の書き換えを
//! 求めるので、全て消した (種類にも無い)。誤りが戻らないことは、型・API の変更、compile-fail の試験、
//! 構文木の構造の規則、または試験そのもの (docs/guards.toml、規則 `guards-tested`) で守る。

mod apis;
mod cache_generations;
mod changed_only;
mod checkout_bytes;
mod ci_scripts;
mod ci_queue;
mod flux_sigs;
mod arch;
mod hot;
mod lazy_flags;
mod com;
mod compat;
mod contract;
mod cost;
mod cpu_approximation;
mod doc;
mod drawing_deferred;
mod dup;
mod evidence;
mod exceptions;
mod artifacts;
mod fast;
mod guest;
mod guests;
mod jit;
mod ledger;
mod lifetime;
mod link;
mod manifest;
mod divisions;
mod no_pie;
mod packed_simd;
mod nodeguests;
mod top_family;
mod window_rects;
mod trials;
mod trial_installs;
mod trial_scenes;
mod trials_store;
mod rewrites;
mod deadlines;
mod quiet;
mod font_substitutes;
mod frame_era;
mod teb_offsets;
mod listed;
mod outputs;
mod leftovers;
mod case_owners;
mod disk_changes;
mod child_uses;
mod declared_once;
mod owned;
mod owners;
mod mutants;
mod pins;
mod reclaim;
mod regions;
mod x87;
mod proof_vtables;
mod flux_arms;
mod flux_views;
mod flux_borrows;
mod flux_ice;
mod api_shadow;
mod machine_ids;
mod measured_indices;
mod query_scan;
mod nls_table;
mod meter;
mod codepage;
mod guest_guarantee;
mod guest_guids;
mod guest_reselect;
mod guest_text;
mod guest_casts;
mod guest_window_values;
mod option_size;
mod names;
mod gdi_rows;
mod gdi_selected;
mod gl_rows;
mod gdiplus;
mod geom_types;
mod oracle_tests;
mod one_blob;
mod one_parse;
mod rows_apart;
mod path_grid;
mod image_formats;
mod guest_call_casts;
mod ported;
mod root_messages;
mod rounding;
mod absent_dll;
mod block_limit;
mod apc_free;
mod last_input;
mod once_position;
mod printf_letters;
mod masked_oracles;
mod late_loads;
mod private_oracles;
mod lent_objects;
mod miss_links;
mod simd_tier;
mod kept_links;
mod link_sets;
mod then_snapshots;
mod arch_doc;
mod clippy_conf;
mod outside_locks;
mod fallbacks;
mod lint_classes;
mod evict;
mod pixel_masks;
mod page_size;
mod nested_locks;
mod agents;
mod dll_layout;
mod doc_paths;
mod ctx_needs;
mod parked_swapped;
mod windows_fields;
mod crt;
mod crt_handlers;
mod crt_quiet;
mod test_build;
mod sst;
mod testfloat;
mod license;
mod lints;
mod os_free_files;
mod personality_layers;
mod syntax;
mod node;
mod replay;
mod rules;
mod scope;
mod shared_libraries;
mod surface_caps;
mod session;
mod size;
mod ship;
mod ssa;
mod ssa_ops;
#[cfg(test)]
mod tests;
mod typed;
mod unsettled_drawn;
mod user;
mod verified;
mod weekly;
mod win16;
mod win32_types;
mod words;
mod workspace_features;
mod x87_tier;

use std::collections::BTreeMap;
use std::path::Path;

pub use self::rules::RULES;

/// リポジトリの中の、文字として読めるファイル。パスは `/` 区切りの相対パス。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repo {
    // 自己試験は一箇所を壊すごとに Repo を複製する。未変更の本文は全てのスレッドで共有する。
    files: BTreeMap<String, std::sync::Arc<str>>,
    /// 中身が実行ファイル (PE・ELF・Wasm) か書庫 (zip・gzip) のファイルのパス。
    pub(crate) artifacts: Vec<String>,
}

/// 読まないディレクトリ (生成物と外から取ってきたもの)。
const SKIPPED_DIRS: [&str; 4] = [".git", "target", "corpus", "artifacts"];

impl Repo {
    /// `root` 以下を読む。
    pub fn load(root: &Path) -> std::io::Result<Repo> {
        let mut repo = Repo::default();
        repo.walk(root, "")?;
        Ok(repo)
    }

    fn walk(&mut self, dir: &Path, prefix: &str) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if entry.file_type()?.is_dir() {
                if !SKIPPED_DIRS.contains(&name.as_str()) {
                    self.walk(&entry.path(), &path)?;
                }
            } else if let Ok(text) = std::fs::read_to_string(entry.path()) {
                // Git の autocrlf によらず、複数行の規則と自己試験は LF のソースを読む。
                // 実機の記録やゲストのデータの改行はそのまま残す。
                let text = if !path.ends_with(".golden") && path != "guest/data.txt" && text.contains("\r\n") {
                    text.replace("\r\n", "\n")
                } else {
                    text
                };
                self.files.insert(path, text.into());
            } else if path.ends_with("golden") {
                // Windows 実機の出力は CP932 のバイト (書体の名前など) を含みうる。行の名前 (ASCII) を読めるよう、
                // UTF-8 でないバイトを置き換えて持つ。
                let bytes = std::fs::read(entry.path())?;
                self.files.insert(path, String::from_utf8_lossy(&bytes).into_owned().into());
            } else if leftovers::packaged(&path) {
                // 中身は文字でないので読まず、置いてあることだけを規則に見せる。
                self.files.insert(path, "".into());
            } else if artifacts::is_artifact(&std::fs::read(entry.path())?) {
                self.artifacts.push(path);
            }
        }
        Ok(())
    }

    /// ファイルの内容。無ければ空。
    #[must_use]
    pub fn text(&self, path: &str) -> &str {
        self.files.get(path).map_or("", AsRef::as_ref)
    }

    /// ファイルがあるか。
    #[must_use]
    pub fn has(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// `prefix` で始まり `suffix` で終わるパスのファイル。
    pub fn under<'a>(&'a self, prefix: &'a str, suffix: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.files
            .iter()
            .filter(move |(path, _)| path.starts_with(prefix) && path.ends_with(suffix))
            .map(|(path, text)| (path.as_str(), text.as_ref()))
    }

    /// ファイルを書き換える (無ければ作る)。
    pub fn edit(&mut self, path: &str, change: impl FnOnce(&str) -> String) {
        let changed = change(self.text(path));
        self.files.insert(path.to_owned(), changed.into());
    }

    /// ファイルの末尾へ足す。
    pub fn append(&mut self, path: &str, more: &str) {
        self.edit(path, |text| format!("{text}\n{more}\n"));
    }

    /// ファイルを消す。
    pub fn remove(&mut self, path: &str) {
        self.files.remove(path);
    }

    /// `prefix` の下の Rust のファイル (`except` を除く) の一行ずつの、パス・行番号 (1 から)・註釈を除いた部分。
    pub(crate) fn code_lines<'a>(&'a self, prefix: &'a str, except: &'a [&'a str]) -> impl Iterator<Item = (&'a str, usize, &'a str)> {
        self.under(prefix, ".rs").filter(move |(path, _)| !except.contains(path)).flat_map(|(path, text)| code_lines(text).map(move |(line, code)| (path, line, code)))
    }

    /// `prefix` の下の Rust のファイル (`except` を除く) で、註釈の外に `needle` を書いた行を `message` の違反にする。
    pub(crate) fn forbid(&self, report: &mut Report, prefix: &str, except: &[&str], needle: &str, message: &str) {
        for (path, line, code) in self.code_lines(prefix, except) {
            if code.contains(needle) {
                report.add(path, line, message);
            }
        }
    }
}

/// 行 `line` の註釈 (`//` から後) を除いた部分。
pub(crate) fn code(line: &str) -> &str {
    line.split("//").next().unwrap_or("")
}

/// 一行ずつの、行番号 (1 から) と註釈を除いた部分。
pub(crate) fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines().enumerate().map(|(at, line)| (at.saturating_add(1), code(line)))
}

/// 見つけた違反。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// 規則の名前。
    pub rule: &'static str,
    /// ファイル。
    pub path: String,
    /// 行 (1 始まり)。
    pub line: usize,
    /// 何が違反で、どう直すか。
    pub message: String,
}

/// 一つの規則が違反を書き込む先。
pub struct Report {
    rule: &'static str,
    findings: Vec<Finding>,
    trees: Trees,
}

/// 自己試験の壊し方の間で使い回す、読んだ結果。
#[derive(Default)]
pub(crate) struct Trees {
    /// 読んだファイル。内容そのもので引く (ハッシュの衝突で別のファイルの木を返さない)。
    by_text: BTreeMap<String, Tree>,
    /// 規則の名前とファイルのパスごとの、[`Report::of_file`] の答え。
    by_file: BTreeMap<(&'static str, String), OfFile>,
}

impl Trees {
    pub(crate) const fn new() -> Trees {
        Trees { by_text: BTreeMap::new(), by_file: BTreeMap::new() }
    }
}

/// 一つのファイルだけで決まる規則の答えと、それを決めた中身。
struct OfFile {
    text: String,
    marked: bool,
    findings: Vec<Finding>,
}

/// 一つのファイルの構文木と、そこから集めた事実。事実は木だけで決まるので、最初に要る時に一度だけ集める。
pub(crate) struct Tree {
    file: std::rc::Rc<syn::File>,
    facts: std::cell::OnceCell<std::rc::Rc<syntax::Facts>>,
}

impl std::fmt::Debug for Report {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Report").field("rule", &self.rule).field("findings", &self.findings).finish_non_exhaustive()
    }
}

impl Report {
    /// 規則 `rule` の空の報告 (台帳を読む所の試験が使う)。
    #[cfg(test)]
    pub(crate) const fn new(rule: &'static str) -> Self {
        Report { rule, findings: Vec::new(), trees: Trees::new() }
    }

    /// `text` を読んだ構文木。同じ報告では同じ内容を読み直さない (lint の自己試験は壊し方ごとに全てのファイルを
    /// 読み直し、変わるのは一つのファイルだけ)。
    pub(crate) fn parsed(&mut self, text: &str) -> syn::Result<std::rc::Rc<syn::File>> {
        self.tree(text).map(|tree| std::rc::Rc::clone(&tree.file))
    }

    /// `text` の事実。構文木と同じく、同じ内容からは一度だけ集める。
    pub(crate) fn facts(&mut self, text: &str) -> syn::Result<std::rc::Rc<syntax::Facts>> {
        self.tree(text).map(|tree| std::rc::Rc::clone(tree.facts.get_or_init(|| std::rc::Rc::new(syntax::Facts::of(&tree.file)))))
    }

    fn tree(&mut self, text: &str) -> syn::Result<&Tree> {
        if !self.trees.by_text.contains_key(text) {
            let file = std::rc::Rc::new(syn::parse_file(text)?);
            self.trees.by_text.insert(text.to_owned(), Tree { file, facts: std::cell::OnceCell::new() });
        }
        self.trees.by_text.get(text).ok_or_else(|| syn::Error::new(proc_macro2::Span::call_site(), "読んだ構文木が無い"))
    }

    /// 一つのファイル (と、crate の印 `marked`) だけで決まる違反を `check` に書かせる。中身の同じファイルは調べ直さない。`check` は関数の
    /// ポインタなので、他のファイルを読む規則は、ここに渡せない。
    pub(crate) fn of_file(&mut self, path: &str, text: &str, marked: bool, check: fn(&str, &str, bool, &mut Report)) {
        let key = (self.rule, path.to_owned());
        if let Some(known) = self.trees.by_file.get(&key).filter(|known| known.marked == marked && known.text == text) {
            self.findings.extend(known.findings.iter().cloned());
            return;
        }
        let before = std::mem::take(&mut self.findings);
        check(path, text, marked, self);
        let findings = std::mem::replace(&mut self.findings, before);
        self.findings.extend(findings.iter().cloned());
        self.trees.by_file.insert(key, OfFile { text: text.to_owned(), marked, findings });
    }

    /// 違反を一つ記録する。
    pub fn add(&mut self, path: &str, line: usize, message: impl Into<String>) {
        self.findings.push(Finding { rule: self.rule, path: path.to_owned(), line, message: message.into() });
    }
}

/// 規則の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 構造の約束: 依存の向き、副作用の置き場、書き方の禁止、公開の面など、多くのファイルか境界に掛かる形。
    Structure,
    /// 台帳と実装の一致: docs/*.toml・*.tsv・*.txt と、コード・試験・実機の出力。
    Ledger,
}

/// 一つの規則。
pub struct Rule {
    /// 名前。
    pub id: &'static str,
    /// 種類。
    pub kind: Kind,
    /// 何を守るか。
    pub about: &'static str,
    /// 検査。
    pub check: fn(&Repo, &mut Report),
    /// 規則が検出しなければならない壊し方。一つ以上。
    pub breaks: &'static [fn(&mut Repo)],
}

impl kome_contract::Source for Repo {
    fn files(&self) -> Vec<(&str, &str)> {
        self.under("", "").collect()
    }

    fn text(&self, path: &str) -> &str {
        Repo::text(self, path)
    }
}

impl kome_contract::Sink for Report {
    fn finding(&mut self, path: &str, line: usize, message: String) {
        self.add(path, line, message);
    }

    fn parsed(&mut self, text: &str) -> syn::Result<std::rc::Rc<syn::File>> {
        Report::parsed(self, text)
    }
}

/// PR が変えたファイルの一覧 (`SAKE_LINT_CHANGED` のファイルの行)。変数が無ければ `None`。
#[cfg(test)]
fn listed_changes() -> std::io::Result<Option<Vec<String>>> {
    std::env::var_os("SAKE_LINT_CHANGED").map(|path| Ok(std::fs::read_to_string(path)?.lines().map(str::to_owned).collect())).transpose()
}

/// 一つの規則を適用する。
#[must_use]
pub fn check(rule: &Rule, repo: &Repo) -> Vec<Finding> {
    check_reusing(rule, repo, &mut Trees::new())
}

/// 一つの規則を適用する。`trees` の構文木を使い、読んだ構文木を足して返す。
pub(crate) fn check_reusing(rule: &Rule, repo: &Repo, trees: &mut Trees) -> Vec<Finding> {
    let mut report = Report { rule: rule.id, findings: Vec::new(), trees: std::mem::take(trees) };
    (rule.check)(repo, &mut report);
    *trees = report.trees;
    report.findings
}

/// `path` の関数ごとに、本体から読んだ事実 (書き込みうる場所、失敗で抜ける位置、契約の有無) を一行ずつ返す。
#[must_use]
pub fn facts(repo: &Repo, path: &str) -> Vec<String> {
    contract::facts(&contract::scope(repo), path)
}

/// docs/architecture.md の依存の表を architecture.toml から作り直した全文。作れなければ `None`。
#[must_use]
pub fn architecture_doc(repo: &Repo) -> Option<String> {
    let mut report = Report { rule: "architecture-doc", findings: Vec::new(), trees: Trees::new() };
    arch_doc::rewritten(repo, &mut report)
}

/// 変換の失敗を別の値で読み替える所のファイルごとの数 (台帳 docs/silent-fallbacks.tsv の行)。
///
/// # 契約
/// - 後: 道筋の順の、数が 1 以上の製品のファイルと数
#[must_use]
pub fn silent_fallback_rows(repo: &Repo) -> Vec<(String, usize)> {
    fallbacks::counted(repo)
}

/// 篩型の注釈の無い関数を docs/flux-pending.txt の形 (篩型を書く順の節の見出しと、節の中で順に並べた「ファイル<TAB>関数の名前」) で返す。
#[must_use]
pub fn flux_pending(repo: &Repo) -> Vec<String> {
    let mut report = Report { rule: "flux-signed", findings: Vec::new(), trees: Trees::new() };
    let mut rows: Vec<(flux_sigs::Priority, String)> = flux_sigs::functions(repo, &mut report)
        .into_iter()
        .filter(|(_, _, _, signed)| *signed == flux_sigs::Signed::No)
        .map(|(path, name, _, _)| (flux_sigs::Priority::of(path), format!("{path}\t{name}")))
        .collect();
    rows.sort();
    rows.dedup();
    let mut out = Vec::new();
    for priority in flux_sigs::Priority::ALL {
        out.push(priority.heading().to_owned());
        out.extend(rows.iter().filter(|(of, _)| *of == priority).map(|(_, row)| row.clone()));
    }
    out
}

/// 規則 `id` の `index` 番目の壊し方で変わるファイル (パスと壊した内容。消えたファイルは `None`)。規則か壊し方が無ければ `None`。
///
/// 規則を試験へ移す前に、壊し方を製品のコードに当てて試験が落ちることを確かめるのに使う (`sake-lint break`)。
#[must_use]
pub fn breakage(repo: &Repo, id: &str, index: usize) -> Option<Vec<(String, Option<String>)>> {
    let rule = RULES.iter().find(|rule| rule.id == id)?;
    let breakage = rule.breaks.get(index)?;
    let mut broken = repo.clone();
    breakage(&mut broken);
    let mut changed: Vec<(String, Option<String>)> = broken
        .files
        .iter()
        .filter(|(path, text)| repo.files.get(*path) != Some(text))
        .map(|(path, text)| (path.clone(), Some(text.to_string())))
        .collect();
    changed.extend(repo.files.keys().filter(|path| !broken.files.contains_key(*path)).map(|path| (path.clone(), None)));
    Some(changed)
}

/// すべての規則を適用する。
#[must_use]
pub fn run(repo: &Repo) -> Vec<Finding> {
    shared_out(RULES, |rule, trees| check_reusing(rule, repo, trees)).into_iter().flatten().collect()
}

/// `items` の一つずつを `work` に渡した結果を、`items` の順で返す。構文木はスレッドを越えられないので、スレッドごとに読んだものを
/// 使い回し、空いたスレッドが次の一つを取る。
fn shared_out<Item: Sync, Out: Send>(items: &[Item], work: impl Fn(&Item, &mut Trees) -> Out + Sync) -> Vec<Out> {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).min(items.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let worker = || {
        let mut trees = Trees::new();
        let mut done = Vec::new();
        while let Some((at, item)) = Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).and_then(|at| Some((at, items.get(at)?))) {
            done.push((at, work(item, &mut trees)));
        }
        done
    };
    let mut found: Vec<(usize, Out)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        workers
            .into_iter()
            .flat_map(|thread| match thread.join() {
                Ok(done) => done,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, out)| out).collect()
}
