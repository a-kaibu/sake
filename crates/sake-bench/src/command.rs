//! `sake bench` のコマンド。sake-cli の `sake` が `bench` の後の引数を [`main`] へ渡す。
//!
//! ```text
//! sake bench [--update] [--table <表のディレクトリ>] [--only <シナリオ>] [--no-instructions] [--contracts <JSON の行の出力>]
//! sake bench --run-one <シナリオ>
//! ```
//!
//! - 既定: 全てのシナリオの数を測り、表 (既定 docs/perf-counts/ のシナリオごとのファイル) と照らす。違えば理由を書いて 1 で終わる。
//! - `--update`: 測った数で表を書き直す (`--only` なら、そのシナリオのファイルだけが変わる)。
//! - ホストの CPU の命令の数は、自分を `valgrind --tool=cachegrind` の下で `--run-one` で動かして数える。
//!   `--no-instructions` なら数えない (表の命令の数の行とは照らさない)。
//! - 命令の列 (sake_bench::codegen) の生成した命令の数も同じ表の `codegen.<名前>` の行と照らし、生成物の一覧を
//!   docs/codegen/<名前>.txt と照らす (`--update` なら書き直す)。`--only codegen.<名前>` で一つだけ。
//! - 測った数で性能契約 (sake_bench::contracts) を確かめる。破れた契約は一行の JSON の診断を標準出力へ書き、
//!   1 で終わる (`--update` でも表を書き直さない)。`--contracts` なら、守った契約も含めた全ての診断をそのファイルへ書く。

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::codegen::{self, FIXTURES, Fixture};
use crate::contracts::evaluate;
use crate::scenarios::{SCENARIOS, Scenario, find, measure, plain_run};
use std::collections::BTreeSet;

use crate::table::{EXTENSION, INSTRUCTIONS, Table, compare, read, write};
use sake_harness::Scratch;
/// 自分を Cachegrind の下で動かすときの、`sake` のこのコマンドの名前。
pub const COMMAND: &str = "bench";
/// 既定の表のディレクトリ。
const TABLE: &str = "docs/perf-counts";
/// 生成物の一覧のディレクトリ。
const LISTINGS: &str = "docs/codegen";
/// 落ちたとき・引数の誤りの終了コード。
const FAILED: u8 = 1;
const USAGE: u8 = 2;

/// 引数。
#[derive(Debug, Default)]
struct Args {
    update: bool,
    table: Option<PathBuf>,
    only: Option<String>,
    instructions: bool,
    run_one: Option<String>,
    contracts: Option<PathBuf>,
}

/// # 契約
/// - 前: なし
/// - 拒む: 知らない選択肢、値の無い選択肢なら、その理由
/// - 後: 読んだ引数 (命令の数は既定で数える)
fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args { instructions: true, ..Args::default() };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} の値がありません"));
        match arg.as_str() {
            "--update" => parsed.update = true,
            "--no-instructions" => parsed.instructions = false,
            "--table" => parsed.table = Some(PathBuf::from(value("--table")?)),
            "--only" => parsed.only = Some(value("--only")?),
            "--run-one" => parsed.run_one = Some(value("--run-one")?),
            "--contracts" => parsed.contracts = Some(PathBuf::from(value("--contracts")?)),
            other => return Err(format!("知らない引数: {other}")),
        }
    }
    Ok(parsed)
}

/// # 契約
/// - 前: なし
/// - 後: 引数 `args` (`bench` の後) のとおりに測って照らした終了コード (通れば 0、落ちれば FAILED、誤りは USAGE)
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
pub fn main(args: impl Iterator<Item = String>) -> ExitCode {
    let args = match parse(args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("sake bench: {message}");
            return ExitCode::from(USAGE);
        }
    };
    match execute(&args) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("sake bench: {message}");
            ExitCode::from(USAGE)
        }
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: シナリオが無い、測れない、表を読み書きできなければ、その理由
/// - 後: 測って照らした (または書き直した) 終了コード
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
fn execute(args: &Args) -> Result<u8, String> {
    if let Some(name) = &args.run_one {
        // Cachegrind の下で一つだけ動かす (数えるのは計測器なしの実行だけ)。
        let scenario = find(name).ok_or(format!("知らないシナリオ: {name}"))?;
        plain_run(scenario)?;
        return Ok(0);
    }
    let (scenarios, fixtures): (Vec<Scenario>, Vec<Fixture>) = match &args.only {
        Some(name) => match name.strip_prefix("codegen.") {
            Some(fixture) => (Vec::new(), vec![codegen::find(fixture).ok_or(format!("知らない命令の列: {fixture}"))?]),
            None => (vec![find(name).ok_or(format!("知らないシナリオ: {name}"))?], Vec::new()),
        },
        None => (SCENARIOS.to_vec(), FIXTURES.to_vec()),
    };
    let mut measured = Table::new();
    let mut listings = Vec::new();
    for fixture in &fixtures {
        let generated = codegen::measure(&mut measured, *fixture)?;
        listings.push((*fixture, codegen::listing(*fixture, &generated)));
    }
    for scenario in &scenarios {
        measure(&mut measured, *scenario)?;
        if args.instructions {
            let count = instructions(scenario.name)?;
            measured.insert((scenario.name.to_owned(), INSTRUCTIONS.to_owned()), count);
        }
        eprintln!("sake bench: {} を測った", scenario.name);
    }
    let verdicts = evaluate(&measured);
    if let Some(out) = &args.contracts {
        let lines: String = verdicts.iter().map(|verdict| verdict.json() + "\n").collect();
        std::fs::write(out, lines).map_err(|error| format!("{}: {error}", out.display()))?;
    }
    let broken: Vec<_> = verdicts.iter().filter(|verdict| !verdict.holds()).collect();
    if !broken.is_empty() {
        eprintln!("sake bench: {} の性能契約が破れた (診断は標準出力の JSON の行):", broken.len());
        for verdict in &broken {
            eprintln!("  {}/{}: {}", verdict.contract.rule, verdict.contract.case, verdict.contract.about);
            println!("{}", verdict.json());
        }
        return Ok(FAILED);
    }
    eprintln!("sake bench: {} の性能契約を守った", verdicts.len());
    let path = args.table.clone().unwrap_or_else(|| PathBuf::from(TABLE));
    let mut recorded = read_dir(&path)?;
    if !args.instructions {
        recorded.retain(|(_, name), _| name != INSTRUCTIONS);
    }
    if args.update {
        let mut updated = read_dir(&path)?;
        let remeasured = |scenario: &str| scenarios.iter().any(|wanted| wanted.name == scenario) || fixtures.iter().any(|fixture| codegen::scenario(*fixture) == scenario);
        updated.retain(|(scenario, name), _| !remeasured(scenario) || (!args.instructions && name == INSTRUCTIONS));
        updated.extend(measured);
        write_dir(&path, &updated)?;
        std::fs::create_dir_all(LISTINGS).map_err(|error| format!("{LISTINGS}: {error}"))?;
        for (fixture, text) in &listings {
            let file = Path::new(LISTINGS).join(format!("{}.txt", fixture.name));
            std::fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))?;
        }
        eprintln!("sake bench: {} を書き直した", path.display());
        return Ok(0);
    }
    let mut failures = compare(&recorded, &measured, args.only.as_deref());
    for (fixture, text) in &listings {
        let file = Path::new(LISTINGS).join(format!("{}.txt", fixture.name));
        let old = std::fs::read_to_string(&file).unwrap_or_default();
        if let Some(difference) = codegen::first_difference(&old, text) {
            failures.push(format!("{} の生成物が記録と違う ({difference})。sake bench --update で書き直し、git diff {} で前後を読む", codegen::scenario(*fixture), file.display()));
        }
    }
    if failures.is_empty() {
        println!("sake bench: {} のシナリオと {} の命令の列の数が記録と合う", scenarios.len(), fixtures.len());
        Ok(0)
    } else {
        eprintln!("sake bench: 性能の数のゲートに落ちた:");
        for failure in &failures {
            eprintln!("  {failure}");
        }
        Ok(FAILED)
    }
}

/// シナリオ `name` を Cachegrind の下で動かした、ホストの CPU の命令の数。
///
/// # 契約
/// - 前: なし
/// - 拒む: valgrind を動かせない、失敗した、数を読めなければ、その理由
/// - 後: 自分を `bench --run-one name` で Cachegrind の下で動かした命令の数 (Ir)
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 一時のディレクトリは消す
fn instructions(name: &str) -> Result<u64, String> {
    let me = std::env::current_exe().map_err(|error| format!("自分の実行ファイル: {error}"))?;
    let scratch = Scratch::new("bench").map_err(|error| format!("一時ディレクトリ: {error}"))?;
    let out = scratch.join(format!("{name}.cachegrind"));
    let status = Command::new("valgrind")
        .args(["--tool=cachegrind", "--cache-sim=no", "--branch-sim=no", "--quiet"])
        .arg(format!("--cachegrind-out-file={}", out.display()))
        .arg(&me)
        .args([COMMAND, "--run-one", name])
        .status()
        .map_err(|error| format!("valgrind を動かせない ({error})。--no-instructions で命令の数を数えずに測れる"))?;
    if !status.success() {
        return Err(format!("{name}: Cachegrind の下の実行が失敗した ({status})"));
    }
    summary(&out)
}

/// Cachegrind の出力ファイルの `summary:` の行の数。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない、summary の行が無いか整数でなければ、その理由
/// - 後: summary の行の最初の数 (Ir)
fn summary(path: &Path) -> Result<u64, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let line = text.lines().find_map(|line| line.strip_prefix("summary:")).ok_or(format!("{}: summary の行が無い", path.display()))?;
    let first = line.split_whitespace().next().unwrap_or_default();
    first.parse::<u64>().map_err(|error| format!("{}: summary {first}: {error}", path.display()))
}

/// 表のディレクトリ `dir` の全てのシナリオのファイルを読む。ディレクトリが無ければ空の表。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めないファイル、名前が UTF-8 でないファイル、[`read`] の拒む行は、その理由 @test(a_table_directory_round_trips)
/// - 後: 拡張子 tsv の全てのファイルの行の表 @test(a_table_directory_round_trips)
fn read_dir(dir: &Path) -> Result<Table, String> {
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
/// - 前: なし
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
/// - 前: なし
/// - 拒む: 作れない・書けない・消せないファイルは、その理由
/// - 後: [`read_dir`] で `table` に読み戻るディレクトリ @test(a_table_directory_round_trips)
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば、一部のシナリオのファイルだけが新しい
fn write_dir(dir: &Path, table: &Table) -> Result<(), String> {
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

/// 記録した数 (リポジトリの docs/perf-counts/)。試験が性能契約を記録に当てるのに使う。
///
/// # 契約
/// - 前: なし
/// - 後: リポジトリの表の全て。読めなければ panic @test(the_recorded_counts_keep_every_contract)
#[cfg(test)]
pub(crate) fn recorded() -> Table {
    read_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(TABLE)).unwrap_or_else(|error| panic!("{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_directory_round_trips() {
        let scratch = sake_harness::Scratch::new("bench-table").unwrap();
        let dir = scratch.path().join("counts");
        assert_eq!(read_dir(&dir), Ok(Table::new()));
        let row = |scenario: &str, name: &str, value: u64| ((scenario.to_owned(), name.to_owned()), value);
        let original: Table = [row("a.x", "steps", 10), row("b", INSTRUCTIONS, 7), row("c", "allocs", 1)].into_iter().collect();
        write_dir(&dir, &original).unwrap();
        std::fs::write(dir.join("notes.txt"), "表ではない").unwrap();
        assert_eq!(read_dir(&dir), Ok(original.clone()));
        // 表から消えたシナリオのファイルは消え、他の拡張子のファイルは残る。
        let mut fewer = original;
        fewer.retain(|(scenario, _), _| scenario != "c");
        write_dir(&dir, &fewer).unwrap();
        assert!(!dir.join("c.tsv").exists() && dir.join("notes.txt").exists());
        assert_eq!(read_dir(&dir), Ok(fewer));
        std::fs::write(dir.join("d.tsv"), "allocs\tmany\n").unwrap();
        assert!(read_dir(&dir).unwrap_err().contains("d の 1 行目"));
    }
}
