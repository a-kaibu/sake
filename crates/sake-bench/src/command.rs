//! `sake-bench` のコマンド。実行ファイル (src/main.rs) が引数を [`main`] へ渡す。
//!
//! ```text
//! sake-bench [--table <表のディレクトリ> [--update | --allow-increase] [--waivers <理由つきの行のファイル>]... [--summary <Markdown の出力>]] [--only <シナリオ>] [--no-instructions] [--contracts <JSON の行の出力>]
//! sake-bench --run-one <シナリオ>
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
use crate::waivers;
use std::collections::BTreeSet;

use crate::report::broken;
use crate::table::{Comparison, EXTENSION, INSTRUCTIONS, Increase, Table, compare, read, write};
use sake_harness::Scratch;
mod files;
use files::{append_summary, read_dir, write_dir};
mod summary;
use summary::instructions;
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
    waivers: Vec<PathBuf>,
    table: Option<PathBuf>,
    summary: Option<PathBuf>,
    only: Option<String>,
    instructions: bool,
    run_one: Option<String>,
    contracts: Option<PathBuf>,
}

/// 読んだ引数 (命令の数は既定で数える)。
fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args { instructions: true, ..Args::default() };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} の値がありません"));
        match arg.as_str() {
            "--update" => parsed.update = true,
            "--allow-increase" => parsed.allow_increase = true,
            "--waivers" => parsed.waivers.push(PathBuf::from(value("--waivers")?)),
            "--summary" => parsed.summary = Some(PathBuf::from(value("--summary")?)),
            "--no-instructions" => parsed.instructions = false,
            "--table" => parsed.table = Some(PathBuf::from(value("--table")?)),
            "--only" => parsed.only = Some(value("--only")?),
            "--run-one" => parsed.run_one = Some(value("--run-one")?),
            "--contracts" => parsed.contracts = Some(PathBuf::from(value("--contracts")?)),
            other => return Err(format!("知らない引数: {other}")),
        }
    }
    if parsed.table.is_none() && (parsed.update || parsed.allow_increase || parsed.summary.is_some() || !parsed.waivers.is_empty()) {
        return Err("--update・--allow-increase・--summary は --table <表のディレクトリ> と使う".to_owned());
    }
    if parsed.update && parsed.allow_increase {
        return Err("--update と --allow-increase は一緒に使えない".to_owned());
    }
    Ok(parsed)
}

/// 引数 `args` のとおりに測って照らした終了コード (通れば 0、落ちれば FAILED、誤りは USAGE)。
pub fn main(args: impl Iterator<Item = String>) -> ExitCode {
    let args = match parse(args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("sake-bench: {message}");
            return ExitCode::from(USAGE);
        }
    };
    match execute(&args) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("sake-bench: {message}");
            ExitCode::from(USAGE)
        }
    }
}

/// 測って照らした (または書き直した) 終了コード。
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
        eprintln!("sake-bench: {} を測った", scenario.name);
    }
    for (name, count) in names.iter().zip(counted) {
        measured.insert(((*name).to_owned(), INSTRUCTIONS.to_owned()), count);
    }
    let verdicts = evaluate(&measured);
    if let Some(out) = &args.contracts {
        let lines: String = verdicts.iter().map(|verdict| verdict.json() + "\n").collect();
        std::fs::write(out, lines).map_err(|error| format!("{}: {error}", out.display()))?;
    }
    if broken(&verdicts, args.instructions) {
        return Ok(FAILED);
    }
    eprintln!("sake-bench: {} の性能契約を守った", verdicts.len());
    let Some(path) = &args.table else {
        println!("sake-bench: {} のシナリオと {} の命令の列を測った (照らす表は --table)", scenarios.len(), fixtures.len());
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
        eprintln!("sake-bench: {} を書き直した", path.display());
        return Ok(0);
    }
    let mut before = read_dir(path)?;
    if !args.instructions {
        before.retain(|(_, name), _| name != INSTRUCTIONS);
    }
    let increase = if args.allow_increase { Increase::Allowed } else { Increase::Refused };
    let mut waived = Table::new();
    for file in &args.waivers {
        let text = std::fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))?;
        waivers::read(&file.display().to_string(), &text, &mut waived)?;
    }
    let mut comparison = compare(&before, &measured, &waived, args.only.as_deref(), increase);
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
        eprintln!("sake-bench: {note}");
    }
    if let Some(out) = &args.summary {
        append_summary(out, &comparison)?;
    }
    if comparison.failures.is_empty() {
        println!("sake-bench: {} のシナリオと {} の命令の列で、変更前より増えた数は無い (報告 {} 件)", scenarios.len(), fixtures.len(), comparison.notes.len());
        Ok(0)
    } else {
        eprintln!("sake-bench: 性能の数のゲートに落ちた (変更前より増えた。認めるなら docs/perf-waivers に理由つきの行を足すか、PR にラベル perf-increase):");
        for failure in &comparison.failures {
            eprintln!("  {failure}");
        }
        Ok(FAILED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_waiver_file_in_the_repository_reads() {
        // 読めない行は main の bench で初めて落ちるので、PR の試験で先に読む。
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/perf-waivers");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            waivers::read(&path.display().to_string(), &text, &mut Table::new()).unwrap();
        }
    }

    #[test]
    fn counts_follow_the_order_of_names() {
        // 同時に動かしても、数は名前と同じ順に並び、拒んだものは最初の理由で拒む。
        let names = ["a", "bb", "ccc", "dddd", "eeeee", "ffffff", "g", "hh", "iii"];
        let fake = |_: &Path, out: &Path, name: &str| {
            std::fs::write(out, format!("events: Ir\nsummary: {}\n", name.len() * 100)).map_err(|error| error.to_string())?;
            Ok(std::process::ExitStatus::default())
        };
        let counts = super::summary::instructions_with(&names, fake).unwrap();
        assert_eq!(counts, names.iter().map(|name| u64::try_from(name.len() * 100).unwrap()).collect::<Vec<_>>());
        let failing = |me: &Path, out: &Path, name: &str| if name == "ccc" { Err("ccc は動かない".to_owned()) } else { fake(me, out, name) };
        assert_eq!(super::summary::instructions_with(&names, failing), Err("ccc は動かない".to_owned()));
        assert_eq!(super::summary::instructions_with(&[], fake), Ok(Vec::new()));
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
