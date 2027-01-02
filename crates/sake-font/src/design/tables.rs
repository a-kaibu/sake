//! 設計の単位の表の読み方。

use super::*;

/// 長い欄 (送りと余白) が `whole` 個、残りは余白だけの表の、`index` 番目の送りと余白。
///
/// # 契約
/// - 拒む: 長い欄が無いか、表に収まらなければ `None`
/// - 後: 長い欄の範囲なら欄の値。後ろは最後の長い欄の送りと、続く余白 @test(the_extents_follow_the_tables)
#[must_use]
pub fn long_metric(table: Reader<'_>, Metric { whole, index }: Metric) -> Option<(u16, i16)> {
    let last = whole.checked_sub(1)?;
    let advance = table.u16(index.min(last).checked_mul(4)?)?;
    let bearing = match index.checked_sub(whole) {
        None => index.checked_mul(4)?.checked_add(2)?,
        Some(after) => whole.checked_mul(4)?.checked_add(after.checked_mul(2)?)?,
    };
    Some((advance, table.i16(bearing)?))
}

/// cmap の (3, 10) の対応の表。
///
/// # 契約
/// - 拒む: その対応が無いか、読めなければ `None`
/// - 後: 初めの (3, 10) の行の指す所からの表 @test(the_groups_map_characters)
pub(super) fn full_repertoire(cmap: Reader<'_>) -> Option<Reader<'_>> {
    for index in 0..usize::from(cmap.u16(2)?) {
        let at = index.checked_mul(8)?.checked_add(4)?;
        if (cmap.u16(at)?, cmap.u16(at.checked_add(2)?)?) == (3, 10) {
            let start = usize::try_from(cmap.u32(at.checked_add(4)?)?).ok()?;
            return Some(Reader { bytes: cmap.bytes.get(start..)? });
        }
    }
    None
}

/// cmap の (3, 10) の形式 12 の対応の、符号位置 `point` のグリフの番号。
///
/// # 契約
/// - 拒む: その対応が無いか、読めなければ `None`
/// - 後: 符号位置を含む組の番号。どの組にも無ければ 0 @test(the_groups_map_characters)
pub(super) fn grouped(cmap: Reader<'_>, point: u32) -> Option<u16> {
    let table = full_repertoire(cmap)?;
    if table.u16(0)? != 12 {
        return None;
    }
    // 組は符号位置の順: 終わりが `point` より前でない、初めの組を探す。
    let (mut low, mut high) = (0usize, usize::try_from(table.u32(12)?).ok()?);
    let group = |index: usize, word: usize| table.u32(index.checked_mul(12)?.checked_add(16)?.checked_add(word)?);
    while low < high {
        let middle = low.midpoint(high);
        if group(middle, 4)? < point { low = middle.checked_add(1)? } else { high = middle }
    }
    let Some(first) = group(low, 0) else { return Some(0) };
    let Some(after) = point.checked_sub(first) else { return Some(0) };
    if point > group(low, 4)? {
        return Some(0);
    }
    u16::try_from(group(low, 8)?.checked_add(after)?).ok()
}

/// gasp の表 `table` の、大きさ `pixels` の行の振る舞いの印。
///
/// # 契約
/// - 拒む: 表が読めないか、どの行の範囲にも入らなければ `None`
/// - 後: 上限が `pixels` 以上の初めの行の印 @test(the_ranges_give_their_behavior)
#[must_use]
pub fn behavior(table: &[u8], pixels: u16) -> Option<u16> {
    let table = Reader { bytes: table };
    for index in 0..usize::from(table.u16(2)?) {
        let at = index.checked_mul(4)?.checked_add(4)?;
        if pixels <= table.u16(at)? {
            return table.u16(at.checked_add(2)?);
        }
    }
    None
}
