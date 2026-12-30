//! 破れた契約の出し方。

use crate::contracts::{Verdict, allocation_scenarios};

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
