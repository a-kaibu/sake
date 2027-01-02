//! 型・可視性・crate の境では表せない約束だけを、リポジトリの全体に照らす。
//!
//! 規則を足す前に、型か API の形か crate の分け方で防げないかを先に考え、次に試験で確かめられないかを考える。
//! どちらもできない約束だけをここに置く。規則は一つの誤りの跡や、特定のファイルの書き方を見張らない: 見る範囲は
//! 表 (architecture.toml) かファイルの種類で決め、実装を書き直しても規則を直さずに済むようにする。
//! 自己試験は小さな見本のリポジトリで書き、実際のコードの文字列を写さない。

mod arch;
mod doc;
mod dup;
mod fallbacks;
mod filler;
mod guest_handles;
mod guest_overrun;
mod guest_reads;
mod license;
mod listed;
mod lints;
mod manifest;
mod marks;
mod orphans;
mod proof_lists;
mod public;
mod purity;
mod swaps;
mod syntax;
#[cfg(test)]
mod tests;
mod titles;
mod trusted;
mod words;

pub use filler::strip;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// すべての規則。
pub const RULES: &[Rule] = &[
    Rule { id: "dependencies", about: "crate の依存と実行ファイルは architecture.toml が許したものだけ", check: arch::dependencies },
    Rule { id: "host-io", about: "ホストの I/O (ファイル・通信・プロセス・環境変数・スレッド・外の関数) に触れるのは表の host_io のファイルだけ", check: arch::host_io },
    Rule { id: "shipped-btree", about: "配る wasm に入る crate (sake-node の依存) は標準の BTreeMap・BTreeSet でなく sake_ordered を使う", check: arch::shipped_btree },
    Rule { id: "real-time", about: "実時間を読むのは表の real_time のファイルだけ。ほかは kome の仮想の時計を使う", check: arch::real_time },
    Rule { id: "mutable-globals", about: "可変な大域の状態を持つのは表の thread_locals と process_globals のファイルだけ", check: arch::mutable_globals },
    Rule { id: "required-lints", about: "どの crate も rustc と clippy の同じ禁止を使い、外すのは表の omits に理由を書いたものだけ", check: lints::required },
    Rule { id: "no-local-allow", about: "その場で lint を黙らせない", check: lints::no_local_allow },
    Rule { id: "dup", about: "同じ処理を二か所に書かない。意図した写しは docs/dup-known.tsv に理由を書く", check: dup::dup },
    Rule { id: "escape-comments", about: "コメントに書いて実装を済ませない (escape-words.txt の語を書かない)", check: words::escape_comments },
    Rule { id: "no-skipped-tests", about: "試験を外す属性を書かない", check: words::no_skipped_tests },
    Rule { id: "evidence-marks", about: "文書の @test(名前)・@kani(名前) が、実在する試験・証明を指す", check: marks::evidence },
    Rule { id: "silent-fallbacks", about: "整数の変換の失敗を、その場で選んだ値で読み替えない", check: fallbacks::silent_fallbacks },
    Rule { id: "absent-reasons", about: "配る wasm に入る crate は、値が無いときの代わりの値を、無い理由 (sake_num::Absent) と一緒に書く", check: fallbacks::absent_reasons },
    Rule { id: "swappable-arguments", about: "配る wasm に入る crate の pub fn は、同じ基本の型の引数を二つ以上取らない", check: swaps::swappable_arguments },
    Rule { id: "shell-calculations", about: "sake に依存する crate は計算をせず、純粋な crate の関数を呼ぶ", check: purity::calculations },
    Rule { id: "unproven-calculations", about: "純粋な crate の、分岐か計算をする pub fn は、性質の試験か証明が呼ぶ", check: purity::unproven },
    Rule { id: "flux-trusted", about: "Flux の検査を外した所 (trusted) を増やさない", check: trusted::trusted_marks },
    Rule { id: "no-titles", about: "製品のコードは作品で分岐しない (実行ファイルの名前を書かない)", check: titles::no_titles },
    Rule { id: "public-repository", about: "公開のリポジトリに、利用者のフォルダ・測った機械の番号・ログの伏せ字・実行ファイルと書庫を置かない", check: public::public_repository },
    Rule { id: "guest-overrun", about: "ゲストの記録に、源が WIC の場所を超えて書く呼び出しが無い", check: guest_overrun::guest_overrun },
    Rule { id: "guest-pixel-scans", about: "ゲストは、絵の全体を一画素ずつの呼び出しで読まない", check: guest_reads::guest_pixel_scans },
    Rule { id: "proof-status-lists", about: "証明は、状態の番号を並べて場合分けしない", check: proof_lists::proof_status_lists },
    Rule { id: "guest-handle-bits", about: "ゲストは、起動ごとに変わるハンドルの値の上の位を出さない", check: guest_handles::guest_handle_bits },
    Rule { id: "orphan-sources", about: "src の下の .rs はどれかの mod から宣言する", check: orphans::orphan_sources },
    Rule { id: "listed-once", about: "x64 のゲストのソースの一覧は同じソースを二度並べない", check: listed::listed_once },
    Rule { id: "license", about: "LICENSE と全ての Cargo.toml が PolyForm Noncommercial 1.0.0 である", check: license::polyform_noncommercial },
];

/// 一つの規則。
#[derive(Debug)]
pub struct Rule {
    /// 名前。
    pub id: &'static str,
    /// 何を守るか。
    pub about: &'static str,
    /// 検査。
    pub check: fn(&Repo, &mut Report),
}

/// 一つのファイルの中身と、そこから一度だけ集める事実。
#[derive(Debug, Default)]
struct File {
    text: String,
    facts: OnceLock<Result<syntax::Facts, Unreadable>>,
}

impl File {
    /// 初めに求めた時に一度だけ集める。
    fn facts(&self) -> &Result<syntax::Facts, Unreadable> {
        self.facts.get_or_init(|| syntax::Facts::read(&self.text))
    }
}

/// 構文木に読めなかった所。
#[derive(Clone, Debug)]
pub(crate) struct Unreadable {
    line: usize,
    why: String,
}

/// リポジトリの中の、文字として読めるファイル。パスは `/` 区切りの相対パス。
#[derive(Debug, Default)]
pub struct Repo {
    files: BTreeMap<String, File>,
    /// 中身が実行ファイルか書庫のファイルのパス。
    pub(crate) artifacts: Vec<String>,
}

/// 読まないディレクトリ (生成物と外から取ってきたもの)。
const SKIPPED_DIRS: [&str; 4] = [".git", "target", "corpus", "artifacts"];

impl Repo {
    /// `root` 以下を読む。
    ///
    /// # Errors
    /// ディレクトリかファイルを読めなければ、その失敗。
    pub fn load(root: &Path) -> std::io::Result<Self> {
        let mut repo = Self::default();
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
                continue;
            }
            match String::from_utf8(std::fs::read(entry.path())?) {
                Ok(text) => self.put(&path, text),
                Err(error) if public::is_artifact(error.as_bytes()) => self.artifacts.push(path),
                // Windows 実機の出力は CP932 のバイトを含みうる。ASCII の部分だけを見る。
                Err(error) if path.ends_with("golden") => self.put(&path, String::from_utf8_lossy(error.as_bytes()).into_owned()),
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// ファイルを置く。
    pub(crate) fn put(&mut self, path: &str, text: String) {
        self.files.insert(path.to_owned(), File { text, facts: OnceLock::new() });
    }

    /// ファイルの内容。無ければ空。
    pub(crate) fn text(&self, path: &str) -> &str {
        self.files.get(path).map_or("", |file| file.text.as_str())
    }

    /// ファイルがあるか。
    pub(crate) fn has(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// `prefix` で始まり `suffix` で終わるパスのファイル。
    pub(crate) fn under<'a>(&'a self, prefix: &'a str, suffix: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.files
            .iter()
            .filter(move |(path, _)| path.starts_with(prefix) && path.ends_with(suffix))
            .map(|(path, file)| (path.as_str(), file.text.as_str()))
    }

    /// 全ての Rust のファイル (製品・検査・試験)。
    pub(crate) fn rust(&self) -> impl Iterator<Item = (&str, &str)> {
        ["crates/", "checks/", "fuzz/"].into_iter().flat_map(|root| self.under(root, ".rs"))
    }

    /// 製品のコード (crates/ の src の下。証明と、ファイルに分けた試験は除く)。
    pub(crate) fn product(&self) -> impl Iterator<Item = (&str, &str)> {
        self.under("crates/", ".rs").filter(|(path, _)| {
            path.contains("/src/") && !path.starts_with("crates/sake-lint/") && !path.ends_with("/proofs.rs") && !path.ends_with("/tests.rs") && !path.contains("/tests/")
        })
    }

    /// 全ての Rust のファイルの事実を、並べて集める。規則は同じ順にファイルを見るので、先に集めないと互いを待つ。
    fn read_all(&self) {
        let files: Vec<&File> = self.files.iter().filter(|(path, _)| Path::new(path).extension().is_some_and(|extension| extension == "rs")).map(|(_, file)| file).collect();
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
                scope.spawn(|| {
                    while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let _read = file.facts();
                    }
                });
            }
        });
    }

    /// Rust のファイル `path` の事実。無いか読めなければ `None` (読めないことは [`Repo::facts`] を使う規則が報告する)。
    pub(crate) fn read(&self, path: &str) -> Option<&syntax::Facts> {
        self.files.get(path)?.facts().as_ref().ok()
    }

    /// Rust のファイル `path` の事実。読めなければ報告して `None`。
    pub(crate) fn facts(&self, path: &str, report: &mut Report) -> Option<&syntax::Facts> {
        let file = self.files.get(path)?;
        match file.facts() {
            Ok(facts) => Some(facts),
            Err(error) => {
                report.add(path, error.line, format!("構文木に読めない: {}", error.why));
                None
            }
        }
    }
}

/// 一行ずつの、行番号 (1 から) と行。
pub(crate) fn numbered(text: &str) -> impl Iterator<Item = (usize, &str)> {
    (1..).zip(text.lines())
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
#[derive(Debug)]
pub struct Report {
    rule: &'static str,
    findings: Vec<Finding>,
}

impl Report {
    pub(crate) const fn new(rule: &'static str) -> Self {
        Self { rule, findings: Vec::new() }
    }

    /// 違反を一つ記録する。
    pub(crate) fn add(&mut self, path: &str, line: usize, message: impl Into<String>) {
        self.findings.push(Finding { rule: self.rule, path: path.to_owned(), line, message: message.into() });
    }
}

/// すべての規則を、規則ごとのスレッドで適用する。
#[must_use]
pub fn run(repo: &Repo) -> Vec<Finding> {
    repo.read_all();
    std::thread::scope(|scope| {
        let checks: Vec<_> = RULES
            .iter()
            .map(|rule| {
                scope.spawn(|| {
                    let mut report = Report::new(rule.id);
                    (rule.check)(repo, &mut report);
                    report.findings
                })
            })
            .collect();
        checks.into_iter().flat_map(|check| check.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}
