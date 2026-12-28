//! sake の進み具合を数えて書く。数え方は [`sake_progress_core`]。
//!
//! API の数は、組み上がった関数の表 ([`sake_windows::SHELF`]) と、各 OS の表から取る (ソースの文字を読まないので、表の書き方が変わっても壊れない)。

mod apis;
mod tree;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sake_progress_core::history::{self, Sample};
use sake_progress_core::html;
use sake_progress_core::page::{self, Report};

const USAGE: &str = "使い方:
  sake-progress report 根 出力先 日時 コミット   報告 (progress.md・progress.html・progress.json) を書き、推移 (history.tsv) に今の行を足す
  sake-progress sample 根 出力先 日時 コミット   根の木のソースだけを数えて、推移に一行足す (昔の版を数えるのに使う)";

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

/// 推移の表を読む。無いファイルは空の推移。
fn stored(table: &Path) -> Result<Vec<Sample>, String> {
    match table.try_exists() {
        Ok(true) => history::read(&read(table)?),
        Ok(false) => Ok(Vec::new()),
        Err(error) => Err(format!("{}: {error}", table.display())),
    }
}

/// 根の木に置いた推移 (docs/progress-history.tsv) と出力先の推移を合わせ、根の木の今の行を足して返す。
fn record(root: &Path, out: &Path, at: &str, commit: &str) -> Result<(Vec<Sample>, tree::Tree), String> {
    std::fs::create_dir_all(out).map_err(|error| format!("{}: {error}", out.display()))?;
    let table = out.join("history.tsv");
    let mut samples = stored(&root.join("docs/progress-history.tsv"))?;
    for one in stored(&table)? {
        history::add(&mut samples, one);
    }
    let counted = tree::count(root, at, commit)?;
    history::add(&mut samples, counted.sample.clone());
    write(&table, &history::write(&samples))?;
    Ok((samples, counted))
}

fn answer(args: &[&str]) -> Result<bool, String> {
    match args {
        ["sample", root, out, at, commit] => record(Path::new(root), Path::new(out), at, commit).map(|_| true),
        ["report", root, out, at, commit] => {
            let (root, out) = (PathBuf::from(root), PathBuf::from(out));
            let (samples, counted) = record(&root, &out, at, commit)?;
            let (functions, methods) = apis::windows(&root)?;
            let report = Report {
                functions,
                methods,
                linux: apis::linux(&root)?,
                mac: apis::mac(&root)?,
                trials: tree::trials(&root)?,
                refusals: counted.refusals,
                history: samples,
            };
            write(&out.join("progress.md"), &page::markdown(&report))?;
            write(&out.join("progress.html"), &html::html(&report, &html::plan(&read(&root.join("ROADMAP.md"))?)))?;
            write(&out.join("progress.json"), &serde_json::to_string(&report).map_err(|error| error.to_string())?)?;
            Ok(true)
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    sake_guestbuild::tool::main("sake-progress", answer)
}
