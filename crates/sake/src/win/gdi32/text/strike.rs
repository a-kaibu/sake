//! 埋め込みのビットマップ (EBLC の大きさごとの索引と EBDT の点) の一つの文字の読み出し。OpenType の仕様 (Microsoft Learn の
//! EBLC・EBDT) に従う。読むのは MS ゴシックの使う形だけで、他の形は `None` で断る: 点は 1 ビット、索引の形式は 2 (同じ寸法の
//! 続く番号)・3 (続く番号)・4 (まばらな番号)・5 (同じ寸法のまばらな番号)、点の形式は 5 (寸法は索引、行の境は詰める)・7 (寸法は
//! 点の頭、行の境は詰める)。

use super::ttf::Reader;

/// BitmapSize の一つの長さ。
const BITMAP_SIZE: usize = 48;
/// IndexSubTableArray の一つの長さ。
const SUBTABLE_ENTRY: usize = 8;
/// bigGlyphMetrics の長さ。
const BIG_METRICS: usize = 8;

/// 一つの文字のビットマップ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// 幅 (画素)。
    pub width: u8,
    /// 左端の、ペンからの列 (horiBearingX)。
    pub left: i8,
    /// 上端の、基線からの高さ (horiBearingY)。
    pub above: i8,
    /// 送り幅 (horiAdvance)。
    pub advance: u8,
    /// 点 (上の行から、行の左から、`width` ごとに行)。
    pub dots: Vec<bool>,
}

/// 索引の指す、一つの文字の点の場所。
enum Place {
    /// 寸法は索引にある。
    Shared {
        /// bigGlyphMetrics の EBLC の中の位置。
        metrics: usize,
        /// 点の EBDT の中の位置。
        dots: usize,
    },
    /// EBDT の中の始めと終わり。
    Range(usize, usize),
}

/// EBLC の位置 `at` の u32 を位置にしたもの。
///
/// # 契約
/// - 拒む: 読めなければ `None`
/// - 後: 値 @test(tests::every_menu_letter_matches_the_other_reader)
///
/// 篩型で絞らない: 位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Reader, usize) -> Option<usize>)]
fn offset(eblc: &Reader<'_>, at: usize) -> Option<usize> {
    usize::try_from(eblc.u32(at)?).ok()
}

/// EBLC の `size` 番目の大きさの索引で、グリフ `glyph` を含む副表の (最初の番号, 副表の位置)。
///
/// # 契約
/// - 拒む: 点が 1 ビットでないか、横に並べる印が無いか、読めないか、どの副表の範囲にも無ければ `None`
/// - 後: 表の順で最初の、範囲に `glyph` を含む副表 @test(tests::every_menu_letter_matches_the_other_reader)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Reader, usize, u16) -> Option<(u16, usize)>)]
fn subtable(eblc: &Reader<'_>, size: usize, glyph: u16) -> Option<(u16, usize)> {
    /// BitmapSize の flags の HORIZONTAL_METRICS。
    const HORIZONTAL: u8 = 1;
    let record = size.checked_mul(BITMAP_SIZE)?.checked_add(8)?;
    let (depth, flags) = (*eblc.bytes.get(record.checked_add(46)?)?, *eblc.bytes.get(record.checked_add(47)?)?);
    if depth != 1 || flags & HORIZONTAL == 0 {
        return None;
    }
    let array = offset(eblc, record)?;
    let count = offset(eblc, record.checked_add(8)?)?;
    for index in 0..count {
        let entry = index.checked_mul(SUBTABLE_ENTRY)?.checked_add(array)?;
        let (first, last) = (eblc.u16(entry)?, eblc.u16(entry.checked_add(2)?)?);
        if (first..=last).contains(&glyph) {
            return Some((first, array.checked_add(offset(eblc, entry.checked_add(4)?)?)?));
        }
    }
    None
}

/// 位置 `table` の副表 (最初の番号 `first`) での、グリフ `glyph` の点の場所。
///
/// # 契約
/// - 拒む: 読めないか、モジュールの説明に無い形式の組か、まばらな番号に無ければ `None`
/// - 後: 索引の指す場所 @test(tests::every_menu_letter_matches_the_other_reader)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Reader, u16, usize, u16) -> Option<Place>)]
fn place(eblc: &Reader<'_>, first: u16, table: usize, glyph: u16) -> Option<Place> {
    let forms = (eblc.u16(table)?, eblc.u16(table.checked_add(2)?)?);
    let data = offset(eblc, table.checked_add(4)?)?;
    let body = table.checked_add(8)?;
    let nth = usize::from(glyph.checked_sub(first)?);
    let shared = |nth: usize| {
        let dots = offset(eblc, body)?.checked_mul(nth)?.checked_add(data)?;
        Some(Place::Shared { metrics: body.checked_add(4)?, dots })
    };
    let range = |from: usize, to: usize| {
        let at = |place: usize| data.checked_add(usize::from(eblc.u16(place)?));
        Some(Place::Range(at(from)?, at(to)?))
    };
    match forms {
        (2, 5) => shared(nth),
        (3, 7) => {
            let from = nth.checked_mul(2)?.checked_add(body)?;
            range(from, from.checked_add(2)?)
        }
        (4, 7) => {
            let pairs = body.checked_add(4)?;
            for index in 0..offset(eblc, body)? {
                let pair = index.checked_mul(4)?.checked_add(pairs)?;
                if eblc.u16(pair)? == glyph {
                    return range(pair.checked_add(2)?, pair.checked_add(6)?);
                }
            }
            None
        }
        (5, 5) => {
            let count = body.checked_add(4)?.checked_add(BIG_METRICS)?;
            let listed = count.checked_add(4)?;
            for index in 0..offset(eblc, count)? {
                if eblc.u16(index.checked_mul(2)?.checked_add(listed)?)? == glyph {
                    return shared(index);
                }
            }
            None
        }
        _ => None,
    }
}

/// 寸法 `metrics` (bigGlyphMetrics) と、詰めた 1 ビットの点 `packed` から作ったビットマップ。
///
/// # 契約
/// - 拒む: 寸法の長さが違うか、点が足りなければ `None`
/// - 後: 高さ・幅・horiBearingX・horiBearingY・horiAdvance の寸法と、行の境を詰めた上位のビットからの点 @test(tests::the_dots_are_packed_across_rows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], &[u8]) -> Option<Bitmap>)]
fn unpacked(metrics: &[u8], packed: &[u8]) -> Option<Bitmap> {
    let [height, width, left, above, advance, _, _, _]: [u8; BIG_METRICS] = metrics.try_into().ok()?;
    let count = usize::from(height).checked_mul(usize::from(width))?;
    let dots: Vec<bool> = packed.iter().flat_map(|byte| (0..8u32).map(move |bit| byte.rotate_left(bit) & 0x80 != 0)).take(count).collect();
    (dots.len() == count).then_some(Bitmap { width, left: i8::from_be_bytes([left]), above: i8::from_be_bytes([above]), advance, dots })
}

/// EBLC の `size` 番目の大きさの、グリフ `glyph` のビットマップ。
///
/// # 契約
/// - 拒む: その大きさに無いグリフか、モジュールの説明に無い形か、読めない表なら `None`
/// - 後: 索引の指すビットマップ @test(tests::every_menu_letter_matches_the_other_reader)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Reader, &Reader, usize, u16) -> Option<Bitmap>)]
pub(super) fn bitmap(eblc: &Reader<'_>, ebdt: &Reader<'_>, size: usize, glyph: u16) -> Option<Bitmap> {
    let (first, table) = subtable(eblc, size, glyph)?;
    match place(eblc, first, table, glyph)? {
        Place::Shared { metrics, dots } => unpacked(eblc.bytes.get(metrics..metrics.checked_add(BIG_METRICS)?)?, ebdt.bytes.get(dots..)?),
        Place::Range(from, to) => {
            let (metrics, dots) = ebdt.bytes.get(from..to)?.split_at_checked(BIG_METRICS)?;
            unpacked(metrics, dots)
        }
    }
}

#[cfg(test)]
mod tests;
