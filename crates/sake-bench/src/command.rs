//! `sake bench` のコマンド。sake-cli の `sake` が `bench` の後の引数を [`main`] へ渡す。
//!
//! ```text
//! sake bench [--table <表のディレクトリ> [--update | --allow-increase] [--summary <Markdown の出力>]] [--only <シナリオ>] [--no-instructions] [--contracts <JSON の行の出力>]
//! sake bench --run-one <シナリオ>
//! ```
//!
//! - 既定: 全てのシナリオの数を測り、性能契約を確かめる。表はリポジトリに置かない (sake_bench::table)。
//! - `--table <dir>`: 測った数を、変更前を測った表 (シナリオごとのファイル) と照らす。増えた数があれば理由を書いて
//!   1 で終わり、減った数などは報告する (`--allow-increase` なら増えた数も報告だけ)。`--summary` なら、報告を
//!   Markdown でそのファイルへ足す (CI の要約)。
//! - `--update`: 測った数で表 `<dir>` を書き直す (`--only` なら、そのシナリオのファイルだけが変わる)。CI が変更前の
//!   作業木で使う。
//! - ホストの CPU の命令の数は、自分を `valgrind --tool=cachegrind` の下で `--run-one` で動かして数える。
//!   `--no-instructions` なら数えない (表の命令の数の行とは照らさない)。
//! - 命令の列 (sake_bench::codegen) の生成した命令の数も同じ表の `codegen.<名前>` の行と照らし、生成物の一覧を
//!   `<dir>/codegen/<名前>.txt` と比べて違いを報告する (`--update` なら書き直す)。`--only codegen.<名前>` で一つだけ。
//! - 測った数で性能契約 (sake_bench::contracts) を確かめる。破れた契約は一行の JSON の診断を標準出力へ書き、
//!   1 で終わる (`--update` でも表を書き直さない)。`--contracts` なら、守った契約も含めた全ての診断をそのファイルへ書く。

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::codegen::{self, FIXTURES, Fixture};
use crate::contracts::evaluate;
use crate::scenarios::{SCENARIOS, Scenario, find, measure, plain_run};
use std::collections::BTreeSet;

use crate::table::{Comparison, EXTENSION, INSTRUCTIONS, Increase, Table, compare, read, write};
use sake_harness::Scratch;
/// 自分を Cachegrind の下で動かすときの、`sake` のこのコマンドの名前。
pub const COMMAND: &str = "bench";
/// 表のディレクトリの中の、生成物の一覧のディレクトリ。
const LISTINGS: &str = "codegen";
/// 落ちたとき・引数の誤りの終了コード。
const FAILED: u8 = 1;
const USAGE: u8 = 2;

/// 引数。
#[derive(Debug, Default)]
struct Args {
    update: bool,
    allow_increase: bool,
    table: Option<PathBuf>,
    summary: Option<PathBuf>,
    only: Option<String>,
    instructions: bool,
    run_one: Option<String>,
    contracts: Option<PathBuf>,
}

/// # 契約
/// - 拒む: 知らない選択肢、値の無い選択肢、表の無い --update・--allow-increase・--summary、--update と --allow-increase の両方なら、その理由
/// - 後: 読んだ引数 (命令の数は既定で数える)
fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args { instructions: true, ..Args::default() };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} の値がありません"));
        match arg.as_str() {
            "--update" => parsed.update = true,
            "--allow-increase" => parsed.allow_increase = true,
            "--summary" => parsed.summary = Some(PathBuf::from(value("--summary")?)),
            "--no-instructions" => parsed.instructions = false,
            "--table" => parsed.table = Some(PathBuf::from(value("--table")?)),
            "--only" => parsed.only = Some(value("--only")?),
            "--run-one" => parsed.run_one = Some(value("--run-one")?),
            "--contracts" => parsed.contracts = Some(PathBuf::from(value("--contracts")?)),
            other => return Err(format!("知らない引数: {other}")),
        }
    }
    if parsed.table.is_none() && (parsed.update || parsed.allow_increase || parsed.summary.is_some()) {
        return Err("--update・--allow-increase・--summary は --table <表のディレクトリ> と使う".to_owned());
    }
    if parsed.update && parsed.allow_increase {
        return Err("--update と --allow-increase は一緒に使えない".to_owned());
    }
    Ok(parsed)
}

/// # 契約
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
    // Cachegrind の下の実行 (ほぼ全ての時間) は別のプロセスなので CPU の数だけ同時に動かす。計測器つきの実行は
    // その後で順に測る: 確保を数える計測器はプロセスの全てのスレッドの確保を数えるので、子を動かすスレッドの確保と
    // 重なると数が揺れる。
    let names: Vec<&str> = scenarios.iter().map(|scenario| scenario.name).collect();
    let counted = if args.instructions { instructions(&names)? } else { Vec::new() };
    for scenario in &scenarios {
        measure(&mut measured, *scenario)?;
        eprintln!("sake bench: {} を測った", scenario.name);
    }
    for (name, count) in names.iter().zip(counted) {
        measured.insert(((*name).to_owned(), INSTRUCTIONS.to_owned()), count);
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
    let Some(path) = &args.table else {
        println!("sake bench: {} のシナリオと {} の命令の列を測った (照らす表は --table)", scenarios.len(), fixtures.len());
        return Ok(0);
    };
    let listings_dir = path.join(LISTINGS);
    if args.update {
        let mut updated = read_dir(path)?;
        let remeasured = |scenario: &str| scenarios.iter().any(|wanted| wanted.name == scenario) || fixtures.iter().any(|fixture| codegen::scenario(*fixture) == scenario);
        updated.retain(|(scenario, name), _| !remeasured(scenario) || (!args.instructions && name == INSTRUCTIONS));
        updated.extend(measured);
        write_dir(path, &updated)?;
        std::fs::create_dir_all(&listings_dir).map_err(|error| format!("{}: {error}", listings_dir.display()))?;
        for (fixture, text) in &listings {
            let file = listings_dir.join(format!("{}.txt", fixture.name));
            std::fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))?;
        }
        eprintln!("sake bench: {} を書き直した", path.display());
        return Ok(0);
    }
    let mut before = read_dir(path)?;
    if !args.instructions {
        before.retain(|(_, name), _| name != INSTRUCTIONS);
    }
    let increase = if args.allow_increase { Increase::Allowed } else { Increase::Refused };
    let mut comparison = compare(&before, &measured, args.only.as_deref(), increase);
    for (fixture, text) in &listings {
        let file = listings_dir.join(format!("{}.txt", fixture.name));
        match std::fs::read_to_string(&file) {
            Ok(old) => {
                if let Some(difference) = codegen::first_difference(&old, text) {
                    comparison.notes.push(format!("{} の生成物が変更前と違う ({difference})", codegen::scenario(*fixture)));
                }
            }
            Err(_) => comparison.notes.push(format!("{} の生成物は変更前に無い", codegen::scenario(*fixture))),
        }
    }
    for note in &comparison.notes {
        eprintln!("sake bench: {note}");
    }
    if let Some(out) = &args.summary {
        append_summary(out, &comparison)?;
    }
    if comparison.failures.is_empty() {
        println!("sake bench: {} のシナリオと {} の命令の列で、変更前より増えた数は無い (報告 {} 件)", scenarios.len(), fixtures.len(), comparison.notes.len());
        Ok(0)
    } else {
        eprintln!("sake bench: 性能の数のゲートに落ちた (変更前より増えた。認めるなら PR にラベル perf-increase):");
        for failure in &comparison.failures {
            eprintln!("  {failure}");
        }
        Ok(FAILED)
    }
}

/// 照らし合わせの結果 `comparison` を Markdown でファイル `out` の末尾へ足す (CI の要約)。
///
/// # 契約
/// - 拒む: 開けない・書けないファイルは、その理由
/// - 後: 落ちる理由と報告を箇条書きにした節を足したファイル
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば節は書きかけ
fn append_summary(out: &Path, comparison: &Comparison) -> Result<(), String> {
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

/// シナリオ `names` のそれぞれを Cachegrind の下で動かした、ホストの CPU の命令の数。CPU の数だけ同時に動かす
/// (一つずつ動かすと bench のジョブの大半がこの待ちになる)。一つだけを数える関数は置かない。
///
/// # 契約
/// - 拒む: valgrind を動かせない、失敗した、数を読めなければ、その理由 (最初に見つかったもの)
/// - 後: `names` と同じ順の、自分を `bench --run-one <名前>` で Cachegrind の下で動かした命令の数 (Ir) @test(counts_follow_the_order_of_names)
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 一時のディレクトリは消す
fn instructions(names: &[&str]) -> Result<Vec<u64>, String> {
    instructions_with(names, |me, out, name| {
        Command::new("valgrind")
            .args(["--tool=cachegrind", "--cache-sim=no", "--branch-sim=no", "--quiet"])
            .arg(format!("--cachegrind-out-file={}", out.display()))
            .arg(me)
            .args([COMMAND, "--run-one", name])
            .status()
            .map_err(|error| format!("valgrind を動かせない ({error})。--no-instructions で命令の数を数えずに測れる"))
    })
}

/// [`instructions`] の本体。`run` が自分 `me` のシナリオ `name` を、出力ファイル `out` へ数えて動かす。
///
/// # 契約
/// - 拒む: `run` の拒む理由、失敗した終了、数を読めなければ、その理由 (最初に見つかったもの)
/// - 後: `names` と同じ順の、`out` の summary の数 @test(counts_follow_the_order_of_names)
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 一時のディレクトリは消す
fn instructions_with(names: &[&str], run: impl Fn(&Path, &Path, &str) -> Result<std::process::ExitStatus, String> + Sync) -> Result<Vec<u64>, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let me = std::env::current_exe().map_err(|error| format!("自分の実行ファイル: {error}"))?;
    let scratch = Scratch::new("bench").map_err(|error| format!("一時ディレクトリ: {error}"))?;
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).min(names.len().max(1));
    let one = |name: &str| -> Result<u64, String> {
        let out = scratch.join(format!("{name}.cachegrind"));
        let status = run(&me, &out, name)?;
        if !status.success() {
            return Err(format!("{name}: Cachegrind の下の実行が失敗した ({status})"));
        }
        summary(&out)
    };
    let mut counts: Vec<Option<Result<u64, String>>> = names.iter().map(|_| None).collect();
    std::thread::scope(|scope| {
        let pulled: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut got = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(name) = names.get(at) else { break };
                        got.push((at, one(name)));
                    }
                    got
                })
            })
            .collect();
        for worker in pulled {
            for (at, count) in worker.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)) {
                if let Some(slot) = counts.get_mut(at) {
                    *slot = Some(count);
                }
            }
        }
    });
    counts.into_iter().zip(names).map(|(count, name)| count.unwrap_or_else(|| Err(format!("{name}: 数えられなかった")))).collect()
}

/// Cachegrind の出力ファイルの `summary:` の行の数。
///
/// # 契約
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_follow_the_order_of_names() {
        // 同時に動かしても、数は名前と同じ順に並び、拒んだものは最初の理由で拒む。
        let names = ["a", "bb", "ccc", "dddd", "eeeee", "ffffff", "g", "hh", "iii"];
        let fake = |_: &Path, out: &Path, name: &str| {
            std::fs::write(out, format!("events: Ir\nsummary: {}\n", name.len() * 100)).map_err(|error| error.to_string())?;
            Ok(std::process::ExitStatus::default())
        };
        let counts = instructions_with(&names, fake).unwrap();
        assert_eq!(counts, names.iter().map(|name| u64::try_from(name.len() * 100).unwrap()).collect::<Vec<_>>());
        let failing = |me: &Path, out: &Path, name: &str| if name == "ccc" { Err("ccc は動かない".to_owned()) } else { fake(me, out, name) };
        assert_eq!(instructions_with(&names, failing), Err("ccc は動かない".to_owned()));
        assert_eq!(instructions_with(&[], fake), Ok(Vec::new()));
    }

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
