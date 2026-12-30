//! 本数の結果のファイルの読み書き。

use super::*;

/// 照らし合わせの結果 `comparison` を Markdown でファイル `out` の末尾へ足す (CI の要約)。
pub(super) fn append_summary(out: &Path, comparison: &Comparison) -> Result<(), String> {
    use std::io::Write as _;
    let mut text = String::from("### 性能の数 (変更前との差)\n\n");
    if comparison.failures.is_empty() && comparison.notes.is_empty() {
        text.push_str("変わった数は無い。\n");
    }
    for failure in &comparison.failures {
        text.push_str(&format!("- ❌ {failure}\n"));
    }
    for note in &comparison.notes {
        text.push_str(&format!("- {note}\n"));
    }
    text.push('\n');
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(out).map_err(|error| format!("{}: {error}", out.display()))?;
    file.write_all(text.as_bytes()).map_err(|error| format!("{}: {error}", out.display()))
}

/// 表のディレクトリ `dir` の全てのシナリオのファイルを読む。ディレクトリが無ければ空の表。
///
/// # 契約
/// - 拒む: 読めないファイル、名前が UTF-8 でないファイル、[`read`] の拒む行は、その理由 @test(a_table_directory_round_trips)
/// - 後: 拡張子 tsv の全てのファイルの行の表 @test(a_table_directory_round_trips)
pub(super) fn read_dir(dir: &Path) -> Result<Table, String> {
    let mut table = Table::new();
    for (scenario, path) in scenario_files(dir)? {
        let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        read(&scenario, &text, &mut table)?;
    }
    Ok(table)
}

/// ディレクトリ `dir` のシナリオのファイル (シナリオ、道)。ディレクトリが無ければ空。
///
/// # 契約
/// - 拒む: 読めないディレクトリの項目、名前が UTF-8 でないファイルは、その理由
/// - 後: 拡張子 tsv の全てのファイル @test(a_table_directory_round_trips)
fn scenario_files(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(files) };
    for entry in entries {
        let path = entry.map_err(|error| format!("{}: {error}", dir.display()))?.path();
        if path.extension().is_none_or(|extension| extension != EXTENSION) {
            continue;
        }
        let scenario = path.file_stem().and_then(|stem| stem.to_str()).ok_or(format!("{}: 名前が UTF-8 でない", path.display()))?.to_owned();
        files.push((scenario, path));
    }
    Ok(files)
}

/// 表 `table` を、シナリオごとのファイルとしてディレクトリ `dir` へ書く。表に無いシナリオのファイルは消す。
///
/// # 契約
/// - 拒む: 作れない・書けない・消せないファイルは、その理由
/// - 後: [`read_dir`] で `table` に読み戻るディレクトリ @test(a_table_directory_round_trips)
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば、一部のシナリオのファイルだけが新しい
pub(super) fn write_dir(dir: &Path, table: &Table) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let scenarios: BTreeSet<&str> = table.keys().map(|(scenario, _)| scenario.as_str()).collect();
    for scenario in &scenarios {
        let path = dir.join(format!("{scenario}.{EXTENSION}"));
        std::fs::write(&path, write(table, scenario)).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    for (scenario, path) in scenario_files(dir)? {
        if !scenarios.contains(scenario.as_str()) {
            std::fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    Ok(())
}
