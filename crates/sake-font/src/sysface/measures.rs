//! 字の範囲・送り幅・輪郭の単位の読み方。

use super::*;

/// gasp の範囲の並び。
///
/// # 契約
/// - 拒む: 範囲の数の分だけ読めなければ `None`
/// - 後: (rangeMaxPPEM, rangeGaspBehavior) の表の順 @test(the_small_sizes_use_bitmaps_and_instructions)
pub(super) fn behaviors(gasp: Reader<'_>) -> Option<Vec<(u16, u16)>> {
    let range = |index: usize| {
        let at = index.checked_mul(4)?.checked_add(4)?;
        Some((gasp.u16(at)?, gasp.u16(at.checked_add(2)?)?))
    };
    (0..usize::from(gasp.u16(2)?)).map(range).collect()
}

/// EBLC の埋め込みのビットマップの大きさ (ppemY) の並び。
///
/// # 契約
/// - 拒む: numSizes の分だけ読めなければ `None`
/// - 後: BitmapSize の ppemY の表の順 @test(the_small_sizes_use_bitmaps_and_instructions)
pub(super) fn strikes(eblc: Reader<'_>) -> Option<Vec<u8>> {
    let count = usize::try_from(eblc.u32(4)?).ok()?;
    (0..count).map(|index| eblc.bytes.get(index.checked_mul(48)?.checked_add(53)?).copied()).collect()
}

/// GetOutlineTextMetricsA の寸法の欄を、OS/2・head・hhea・post の表から読む。
///
/// # 契約
/// - 拒む: 欄が表に収まらなければ `None`
/// - 後: 表の値のまま @test(the_pgothic_outline_units_are_read)
pub(super) fn outline_units(os2: Reader<'_>, head: Reader<'_>, hhea: Reader<'_>, post: Reader<'_>) -> Option<OutlineUnits> {
    Some(OutlineUnits {
        panose: *os2.bytes.get(32..42)?.first_chunk::<10>()?,
        embedding: os2.u16(8)?,
        selection: os2.u16(62)?,
        slope: [hhea.i16(18)?, hhea.i16(20)?],
        italic_angle: post.u32(4)?,
        typo: [os2.i16(68)?, os2.i16(70)?, os2.i16(72)?],
        bounds: [head.i16(36)?, head.i16(38)?, head.i16(40)?, head.i16(42)?],
        mac: [hhea.i16(4)?, hhea.i16(6)?, hhea.i16(8)?],
        lowest_ppem: head.u16(46)?,
        subscript: [os2.i16(10)?, os2.i16(12)?, os2.i16(14)?, os2.i16(16)?],
        superscript: [os2.i16(18)?, os2.i16(20)?, os2.i16(22)?, os2.i16(24)?],
        strikeout: [os2.i16(26)?, os2.i16(28)?],
        underline: [post.i16(8)?, post.i16(10)?],
    })
}

/// 寸法の関数の答える、面の文字の範囲: OS/2 の範囲 `written` と、文字の対応 `cmap` (符号位置の順) から。
///
/// OpenType の仕様の usLastCharIndex は、BMP の外の文字のある面では 0xFFFF。Windows 実機 (guest/meiryow.ja-golden のメイリオ) は、
/// そのとき対応にある BMP の最後の文字 (U+FFEE) を答える。
///
/// # 契約
/// - 後: 最後が 0xFFFF なら対応の 0xFFFF より小さい最後の文字 (無ければ 0xFFFF)、他は `written` のまま @test(the_last_character_comes_from_the_map_beyond_the_plane) @test(sake::guests japan::meiryow::the_japanese_host_matches_windows)
pub(super) fn char_range(written: CharRange, cmap: &[(u32, u16)]) -> CharRange {
    if written.last != u16::MAX {
        return written;
    }
    let below = cmap.partition_point(|(code, _)| *code < u32::from(u16::MAX));
    let last = below.checked_sub(1).and_then(|at| cmap.get(at)).and_then(|(code, _)| u16::try_from(*code).ok());
    CharRange { last: last.absent(Absent::Omitted, written.last), ..written }
}

/// hmtx の送り幅の並び (hhea の numberOfHMetrics の数)。
///
/// # 契約
/// - 拒む: numberOfHMetrics が 0 か、hmtx に収まらなければ `None`
/// - 後: hmtx の頭から numberOfHMetrics の advanceWidth @test(the_pgothic_advances_follow_hmtx)
pub(super) fn advances(hhea: Reader<'_>, hmtx: Reader<'_>) -> Option<Vec<u16>> {
    let count = usize::from(hhea.u16(34)?);
    if count == 0 {
        return None;
    }
    (0..count).map(|index| hmtx.u16(index.checked_mul(4)?)).collect()
}

/// 面の埋め込みビットマップの表の添字。前の面と同じ表なら分け合い、初めての表なら `strikes` に足す。
///
/// # 契約
/// - 拒む: EBLC か EBDT が無ければ `None`
/// - 後: 中身の同じ表の添字。無ければ写しを終わりに足した添字 @test(the_faces_share_one_copy_of_the_strikes)
#[flux_rs::spec(fn(&Tables, &mut Vec<Strikes>) -> Option<usize>)]
pub(super) fn shared_strikes(tables: &Tables<'_>, strikes: &mut Vec<Strikes>) -> Option<usize> {
    let places = tables.get(*b"EBLC")?.bytes;
    let images = tables.get(*b"EBDT")?.bytes;
    for (index, known) in strikes.iter().enumerate() {
        if known.places == places && known.images == images {
            return Some(index);
        }
    }
    strikes.push(Strikes { places: places.to_vec(), images: images.to_vec() });
    strikes.len().checked_sub(1)
}
