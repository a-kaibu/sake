//! 文字から字への表 (cmap) の読み方。

use super::*;

/// cmap の形式 4 の読み出し: 符号位置からグリフの番号への対応。
fn cmap4(bytes: &[u8]) -> Option<Vec<(u32, u16)>> {
    let r = Reader { bytes };
    if r.u16(0)? != 4 {
        return None;
    }
    let seg_count = usize::from(r.u16(6)?.checked_div(2)?);
    let mut out = Vec::new();
    let ends_at = 14usize;
    let starts_at = ends_at.checked_add(seg_count.checked_mul(2)?)?.checked_add(2)?;
    let deltas_at = starts_at.checked_add(seg_count.checked_mul(2)?)?;
    let offsets_at = deltas_at.checked_add(seg_count.checked_mul(2)?)?;
    for seg in 0..seg_count {
        let end = u32::from(r.u16(ends_at.checked_add(seg.checked_mul(2)?)?)?);
        let start = u32::from(r.u16(starts_at.checked_add(seg.checked_mul(2)?)?)?);
        let delta = i32::from(r.i16(deltas_at.checked_add(seg.checked_mul(2)?)?)?);
        let offset_at = offsets_at.checked_add(seg.checked_mul(2)?)?;
        let offset = r.u16(offset_at)?;
        if end < start {
            continue;
        }
        for cp in start..=end.min(0xFFFF) {
            if cp == 0xFFFF {
                continue;
            }
            let glyph = if offset == 0 {
                u16::try_from((i32::try_from(cp).ok()?).wrapping_add(delta) & 0xFFFF).ok()?
            } else {
                // idRangeOffset の位置からの相対で読む。
                let at = offset_at
                    .checked_add(usize::from(offset))?
                    .checked_add(usize::try_from(cp.checked_sub(start)?).ok()?.checked_mul(2)?)?;
                let value = r.u16(at)?;
                if value == 0 {
                    0
                } else {
                    u16::try_from((i32::from(value)).wrapping_add(delta) & 0xFFFF).ok()?
                }
            };
            if glyph != 0 {
                out.push((cp, glyph));
            }
        }
    }
    Some(out)
}

/// 文字対応表 `cmap` の中の、字の対応を引く形式 4 の副表と、その対応。
fn unicode_map(cmap: Reader<'_>) -> Option<(&[u8], Vec<(u32, u16)>)> {
    let subs = usize::from(cmap.u16(2)?);
    let mut cands: Vec<(u16, usize)> = Vec::new();
    for i in 0..subs {
        let at = 4usize.checked_add(i.checked_mul(8)?)?;
        let platform = cmap.u16(at)?;
        let encoding = cmap.u16(at.checked_add(2)?)?;
        let offset = usize::try_from(cmap.u32(at.checked_add(4)?)?).ok()?;
        if platform != 3 {
            continue;
        }
        let rank = match encoding {
            10 => 0,
            1 => 1,
            0 => 2,
            _ => continue,
        };
        cands.push((rank, offset));
    }
    cands.sort_unstable();
    // 形式 4 を読めるものを優先順に試す ((3, 10) は形式 12 が多く、読めなければ次に進む)。
    for (_, offset) in cands {
        let Some(subtable) = cmap.bytes.get(offset..) else { continue };
        if let Some(parsed) = cmap4(subtable) {
            return Some((subtable, parsed));
        }
    }
    Some((&[], Vec::new()))
}

/// [`unicode_map`] の対応。無ければ空。
#[must_use]
pub fn character_map(cmap: Reader<'_>) -> Option<Vec<(u32, u16)>> {
    Some(unicode_map(cmap)?.1)
}

/// 文字対応表の区間ごとの (初めの字、字の数)。終わりの印の区間 (0xFFFF) は含まない。
///
/// # 契約
/// - 拒む: 形式 4 の副表が無いか、区間の中にグリフの無い字があれば `None`
/// - 後: 隣り合う区間もつながない、副表の順の並び @test(the_segments_are_kept_apart) @test(sake::guests texttable::the_default_host_matches_windows)
#[must_use]
pub fn segments(cmap: Reader<'_>) -> Option<Vec<(u16, u16)>> {
    let (subtable, pairs) = unicode_map(cmap)?;
    let r = Reader { bytes: subtable };
    let doubled = usize::from(r.u16(6)?);
    let mut found = Vec::new();
    let mut mapped = 0usize;
    for at in (0..doubled).step_by(2) {
        let end = r.u16(at.checked_add(14)?)?;
        let start = r.u16(at.checked_add(doubled)?.checked_add(16)?)?;
        if start == u16::MAX {
            continue;
        }
        let count = end.checked_sub(start)?.checked_add(1)?;
        mapped = mapped.checked_add(usize::from(count))?;
        found.push((start, count));
    }
    (mapped == pairs.len()).then_some(found)
}

/// 符号位置のグリフの番号 (無ければ 0)。
///
/// # 契約
/// - 後: cmap にあればその番号、無ければ 0 @test(sake::guests gdifont::the_default_host_matches_windows)
#[must_use]
pub fn glyph_of(font: &Ttf, cp: u32) -> u16 {
    font.cmap.iter().find(|(c, _)| *c == cp).map(|(_, g)| *g).absent(Absent::NotFound, 0)
}
