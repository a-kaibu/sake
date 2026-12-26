//! 家族から、頼まれた太さ・幅・傾きに合う書体を選ぶ (GetFirstMatchingFont・GetMatchingFonts)。合い方の規則は
//! `sake_dwrite_core::matching`。ここは書体の表の行を引き当てる。

use super::fonts::{FamilyRow, FontRow, Look};
use sake_dwrite_core::matching::{Candidate, Chosen, OBLIQUE, ranking, survivor};
pub(super) use sake_dwrite_core::matching::{Shape, Undecided};

/// 家族 `family` の模倣していない書体から、頼まれた形 `wanted` に最も合う一つ。家族が空なら `None`。
///
/// 並べる手順とは別に、もとの並びの順に、それまでの一番より合うものへ替えていく。家族が斜めに模倣した行を持てば
/// (太さ・幅・傾きの方式の集まり)、斜めに模倣する書体は、しないものの後に見る。順序が推移的でないので、[`ranked`] の先頭と違うことがある
/// (日本語版 Windows 11 の Franklin Gothic や Bookman Old Style の、太さ 750 の斜体。guest/dwfirstpick.ja-golden)。
///
/// # 契約
/// - 拒む: 家族に模倣していない書体が無ければ `None`
/// - 後: 上の順に、より合えば替えて残ったもの @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwmatch_matches_japanese_windows) @test(sake::guests dwtypomatch_matches_japanese_windows) @test(sake::guests dwfirstpick_matches_japanese_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub(super) fn first_match(family: &'static FamilyRow, wanted: Shape) -> Option<Look> {
    first_of(family, family.real, wanted)
}

/// 家族 `family` の模倣していない書体の一部 `fonts` (もとの並びの順) から、[`first_match`] の順に選ぶ。
///
/// # 契約
/// - 拒む: `fonts` が空なら `None`
/// - 後: [`first_match`] の規則で残ったもの @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwmatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub(super) fn first_of(family: &FamilyRow, fonts: &[&'static FontRow], wanted: Shape) -> Option<Look> {
    let held: Vec<_> = fonts.iter().map(|row| (*row, Some(true))).collect();
    first_held(family, &held, wanted).ok().flatten()
}

/// 家族 `family` の書体 `fonts` (もとの並びの順) と、それぞれを選んでよいか (分からなければ `None`) から、[`first_match`] の順に選ぶ。
///
/// 選ぶのは並びを一度辿る勝ち残りなので、分からない書体は「入れる」と「除く」の両方の勝ち残りを辿る。
///
/// # 契約
/// - 拒む: 分からない書体の扱いで答えが変わるなら [`Undecided`]
/// - 後: 選んでよい書体の中で [`first_match`] の規則で残ったもの。無ければ `None` @test(sake::guests dwgdiseg::the_default_host_matches_windows) @test(sake::guests dwfall::the_default_host_matches_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub(super) fn first_held(family: &FamilyRow, fonts: &[(&'static FontRow, Option<bool>)], wanted: Shape) -> Result<Option<Look>, Undecided> {
    let slanted = family.fonts.iter().any(|font| font.simulations & OBLIQUE != 0);
    let candidates: Vec<_> = fonts.iter().map(|(row, held)| Candidate { shape: row.shape, held: *held }).collect();
    Ok(survivor(&candidates, wanted, slanted)?.and_then(|chosen| fonts.get(chosen.at).map(|(row, _)| look(row, chosen))))
}

/// 選んだ行と、足した模倣。
///
/// # 契約
/// - 後: 行と、`chosen` の模倣 @test(sake::guests dwmatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行と模倣はどれでも (組にするだけ)
const fn look(row: &'static FontRow, chosen: Chosen) -> Look {
    Look { row, added: chosen.drawn.simulations }
}

/// 家族の模倣していない書体 `real` (もとの並びの順) を、頼まれた形 `wanted` に合う順に並べる。
///
/// # 契約
/// - 後: 書体を一つずつ、足した模倣と共に、`sake_dwrite_core::matching::ranking` の順 @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwbold::the_default_host_matches_windows) @test(sake::guests dwtypomatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub(super) fn ranked(real: &[&'static FontRow], wanted: Shape) -> Vec<Look> {
    let shapes: Vec<_> = real.iter().map(|font| font.shape).collect();
    ranking(&shapes, wanted).into_iter().filter_map(|chosen| real.get(chosen.at).map(|row| look(row, chosen))).collect()
}
