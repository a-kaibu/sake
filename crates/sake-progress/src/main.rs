//! sake の進み具合を数えて書く。数え方は [`sake_progress_core`]。
//!
//! API の数は、組み上がった関数の表 ([`sake_windows::SHELF`]) と、各 OS の表から取る (ソースの文字を読まないので、表の書き方が変わっても壊れない)。

mod apis;
mod collect;
mod tree;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sake_progress_core::history::{self, Sample};
use sake_progress_core::html;
use sake_progress_core::page::{self, Report};

const USAGE: &str = "使い方:
  sake-progress report 根 出力先 日時 コミット   報告 (progress.md・progress.html・progress.json) を書き、推移 (history.tsv) に今の行を足す
  sake-progress sample 根 出力先 日時 コミット   根の木のソースだけを数えて、推移に一行足す (昔の版を数えるのに使う)
  sake-progress imports 根 展開したアプリの置き場 出力する一覧   アプリの PE から使う DLL の関数を集める (docs/app-imports/名前.tsv を作る)
  sake-progress documented windows-sys の置き場 出力する一覧   公開の説明がある関数の一覧 (docs/documented-exports.tsv) を作る";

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
            let (used, groups) = apis::apps(&root)?;
            let report = Report {
                used,
                groups,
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
        ["imports", root, directory, out] => collect::imports(Path::new(root), Path::new(directory), Path::new(out)).map(|()| true),
        ["documented", sources, out] => collect::documented(Path::new(sources), Path::new(out)).map(|()| true),
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    sake_guestbuild::tool::main("sake-progress", answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sake_progress_core::debt::Ceilings;

    #[test]
    fn stored_history_is_read_merged_and_preserved() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("sake-progress-history-{}", std::process::id()));
        let out = root.join("out");
        let docs = root.join("docs");
        std::fs::create_dir(&root).map_err(sake_guestbuild::tool::at(&root))?;
        std::fs::create_dir(&docs).map_err(sake_guestbuild::tool::at(&docs))?;
        std::fs::create_dir(&out).map_err(sake_guestbuild::tool::at(&out))?;
        let root_table = docs.join("progress-history.tsv");
        let out_table = out.join("history.tsv");
        assert!(stored(&root_table)?.is_empty());
        assert!(stored(&docs).is_err());
        write(&root_table, "at\tcommit\npast\tbroken\n")?;
        assert!(stored(&root_table).is_err());

        let first = Sample {
            at: "2026-12-01T00:00".to_owned(),
            commit: "1111111".to_owned(),
            ceilings: Ceilings { calculations: 1, unexplained: 2, unproven: 3, swappable: 4, trusted: 5 },
            pure: 6,
            shell: 7,
            host: 8,
            long_files: 9,
            refusals: 10,
            refusing_places: 11,
        };
        let old = Sample { at: "2026-12-02T00:00".to_owned(), commit: "2222222".to_owned(), pure: 12, ..Sample::default() };
        let replacement = Sample { shell: 13, ..old.clone() };
        let third = Sample { at: "2026-12-03T00:00".to_owned(), commit: "3333333".to_owned(), host: 14, ..Sample::default() };
        let original = vec![first.clone(), old];
        write(&root_table, &history::write(&original))?;
        assert_eq!(stored(&root_table)?, original);
        write(&out_table, &history::write(&[third.clone(), replacement.clone()]))?;
        write(&root.join("architecture.toml"), "[component.fixture]\ncalculations = 15\n")?;
        let (samples, counted) = record(&root, &out, "2026-12-04T00:00", "4444444")?;
        let current = Sample {
            at: "2026-12-04T00:00".to_owned(),
            commit: "4444444".to_owned(),
            ceilings: Ceilings { calculations: 15, ..Ceilings::default() },
            ..Sample::default()
        };
        assert_eq!(counted.sample, current);
        let expected = vec![first, replacement, third, current];
        assert_eq!(samples, expected);
        assert_eq!(stored(&out_table)?, expected);
        assert_eq!(stored(&root_table)?, original);
        sake_guestbuild::tool::remove(&root)
    }
}
