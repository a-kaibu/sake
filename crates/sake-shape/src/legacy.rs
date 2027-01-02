//! 古い形の kern の表だけの詰め幅。
//!
//! Windows 実機 (guest/dwadvance.golden): IDWriteFontFace1 の GetKerningPairAdjustments と HasKerningPairs は、GPOS の kern の特徴でなく kern の表を読む。
//! Segoe UI の A と V は GPOS と違う値になり、kern の表の無い Yu Gothic UI は詰める組を持たない。

use read_fonts::tables::kern::{Kern, SubtableKind};
use read_fonts::{FontData, FontRead};

/// `glyphs` の並びの、グリフごとの次のグリフとの詰め幅 (em の単位)。最後のグリフは 0。
///
/// # 契約
/// - 拒む: 表が読めないか、横の送りでない詰め幅の部分表があれば `None`
/// - 後: 形式 0 の部分表の組の値を足した数で、グリフと同じ数 @test(the_legacy_table_moves_only_its_pairs) @test(sake::guests dwadvance::the_default_host_matches_windows)
#[must_use]
pub fn legacy_pairs(table: &[u8], glyphs: &[u16]) -> Option<Vec<i32>> {
    let kern = Kern::read(FontData::new(table)).ok()?;
    let mut moved = vec![0_i32; glyphs.len()];
    for subtable in kern.subtables() {
        let subtable = subtable.ok()?;
        if !subtable.is_horizontal() || subtable.is_cross_stream() {
            return None;
        }
        let SubtableKind::Format0(found) = subtable.kind().ok()? else { return None };
        let pairs = found.pairs();
        for (slot, pair) in moved.iter_mut().zip(glyphs.windows(2)) {
            let [left, right] = pair else { return None };
            if let Ok(at) = pairs.binary_search_by_key(&(*left, *right), |entry| (entry.left().to_u16(), entry.right().to_u16())) {
                *slot = slot.checked_add(i32::from(pairs.get(at)?.value()))?;
            }
        }
    }
    Some(moved)
}
