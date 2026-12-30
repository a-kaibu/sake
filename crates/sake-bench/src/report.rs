//! 照らし合わせと契約の結果の出し方。

use std::path::Path;

use crate::contracts::{Verdict, allocation_scenarios};
use crate::table::Comparison;

/// 破れた契約を標準エラーと標準出力へ書く。破れがあれば真。確保の契約が破れていて valgrind を使える
/// (`sites`) なら、回数だけ違う二つの場面の確保した場所の差も書く。
///
/// # 契約
/// - 後: 破れた契約が一つでもあれば真、無ければ何も書かずに偽 @test(a_clean_table_keeps_every_contract)
pub(crate) fn broken(verdicts: &[Verdict], sites: bool) -> bool {
    let broken: Vec<_> = verdicts.iter().filter(|verdict| !verdict.holds()).collect();
    if broken.is_empty() {
        return false;
    }
    eprintln!("sake-bench: {} の性能契約が破れた (診断は標準出力の JSON の行):", broken.len());
    for verdict in &broken {
        eprintln!("  {}/{}: {}", verdict.contract.rule, verdict.contract.case, verdict.contract.about);
        println!("{}", verdict.json());
    }
    for (once, twice) in broken.iter().flat_map(|verdict| allocation_scenarios(verdict)).filter(|_| sites) {
        match crate::sites::grown(once, twice) {
            Ok(text) => eprintln!("sake-bench: {twice} で回数とともに増えた確保の場所 (増えた回数の多い順):\n{text}"),
            Err(error) => eprintln!("sake-bench: 確保の場所を調べられない: {error}"),
        }
    }
    true
}

/// 照らし合わせの結果 `comparison` を Markdown でファイル `out` の末尾へ足す (CI の要約)。
pub(crate) fn append_summary(out: &Path, comparison: &Comparison) -> Result<(), String> {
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
