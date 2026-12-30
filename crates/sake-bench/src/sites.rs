//! 回数だけ違う二つの場面を DHAT の下で動かし、増えた確保の場所を出す。

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use sake_harness::Scratch;
use serde_json::Value;

/// 出す場所の数。
const SHOWN: usize = 10;
/// 一つの場所で出す呼び出し元の数。
const DEPTH: usize = 6;

/// 場面 `once` より `twice` で多かった確保を、呼び出し元の列ごとに、多い順に並べた文。
///
/// # 契約
/// - 拒む: valgrind を動かせない、失敗した、出力を読めなければ、その理由
/// - 後: [`compare`] の文 @test(the_grown_sites_are_listed_most_first)
/// - 失敗: 変えうる 外のファイル — 一時のディレクトリは消す
pub(crate) fn grown(once: &str, twice: &str) -> Result<String, String> {
    let me = std::env::current_exe().map_err(|error| format!("自分の実行ファイル: {error}"))?;
    let scratch = Scratch::new("sites").map_err(|error| format!("一時ディレクトリ: {error}"))?;
    let run = |name: &str| -> Result<BTreeMap<String, u64>, String> {
        let out = scratch.join(format!("{name}.dhat"));
        dhat(&me, &out, name)?;
        let text = std::fs::read_to_string(&out).map_err(|error| format!("{}: {error}", out.display()))?;
        sites(&text)
    };
    Ok(compare(&run(once)?, &run(twice)?))
}

/// 自分 `me` の場面 `name` を DHAT の下で動かし、`out` へ書く。
fn dhat(me: &Path, out: &Path, name: &str) -> Result<(), String> {
    let status = Command::new("valgrind")
        .args(["--tool=dhat", "--num-callers=40", "--quiet"])
        .arg(format!("--dhat-out-file={}", out.display()))
        .arg(me)
        .args(["--run-one", name])
        .status()
        .map_err(|error| format!("valgrind を動かせない ({error})"))?;
    if status.success() { Ok(()) } else { Err(format!("{name}: DHAT の下の実行が失敗した ({status})")) }
}

/// DHAT の出力 `text` の、呼び出し元の列ごとの確保の回数。割り当て器と `alloc` の中の呼び出し元は省く。
///
/// # 契約
/// - 拒む: JSON でない、欄が無ければ、その理由 @test(the_grown_sites_are_listed_most_first)
/// - 後: 呼び出し元の名前を [`DEPTH`] まで連ねた列ごとの回数の和 @test(the_grown_sites_are_listed_most_first)
pub(crate) fn sites(text: &str) -> Result<BTreeMap<String, u64>, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| format!("DHAT の出力: {error}"))?;
    let list = |key: &str| root.get(key).and_then(Value::as_array).ok_or(format!("DHAT の出力に {key} が無い"));
    let frames = list("ftbl")?;
    let mut out = BTreeMap::new();
    for point in list("pps")? {
        let blocks = point.get("tbk").and_then(Value::as_u64).ok_or("DHAT の出力に tbk が無い")?;
        let stack = point.get("fs").and_then(Value::as_array).ok_or("DHAT の出力に fs が無い")?;
        let names: Vec<&str> = stack
            .iter()
            .filter_map(|at| frames.get(usize::try_from(at.as_u64()?).ok()?)?.as_str())
            .map(function)
            .collect();
        // 実行ファイルを組み立てる確保は場面の準備で、回数の型の引数が呼び出し元の名前に入るため二つの場面で別の場所に見える。
        if names.iter().any(|name| name.contains("sake_testkit::synth")) {
            continue;
        }
        let names: Vec<&str> = names
            .into_iter()
            .filter(|name| !allocator(name))
            .take(DEPTH)
            .collect();
        let sum: &mut u64 = out.entry(names.join(" <- ")).or_default();
        *sum = sum.saturating_add(blocks);
    }
    Ok(out)
}

/// DHAT の呼び出し元の一行 (`0x…: 名前 (in …)`) の名前。
fn function(frame: &str) -> &str {
    let name = frame.split_once(": ").map_or(frame, |(_, rest)| rest);
    name.split_once(" (").map_or(name, |(name, _)| name)
}

/// 割り当て器と標準の入れ物の中の関数か。
fn allocator(name: &str) -> bool {
    ["malloc", "calloc", "realloc", "__rust", "__rdl", "alloc::", "<alloc::", "std::alloc", "<sake_prof::alloc", "sake_prof::alloc"].iter().any(|prefix| name.starts_with(prefix))
}

/// `once` より `twice` で回数が多い場所を、増えた回数の多い順に [`SHOWN`] 件まで一行ずつ。
///
/// # 契約
/// - 後: 増えた回数と呼び出し元の列 @test(the_grown_sites_are_listed_most_first)
pub(crate) fn compare(once: &BTreeMap<String, u64>, twice: &BTreeMap<String, u64>) -> String {
    let mut grown: Vec<(u64, &str)> = twice.iter().filter_map(|(site, &count)| Some((count.checked_sub(once.get(site).copied().unwrap_or(0)).filter(|&more| more > 0)?, site.as_str()))).collect();
    grown.sort_unstable_by(|a, b| b.cmp(a));
    let lines: Vec<String> = grown.iter().take(SHOWN).map(|(more, site)| format!("  +{more} {site}\n")).collect();
    lines.concat()
}
