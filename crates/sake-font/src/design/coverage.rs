//! 面が対応する符号位置の範囲、縦の字形、色の表 (cmap・GSUB・COLR・CPAL)。

use super::super::sysface::FontFile;
use super::super::ttf::Reader;
use super::tables::full_repertoire;

/// 面の色の表。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colors {
    /// 色のグリフ (COLR と CPAL) があるか。
    pub colored: bool,
    /// CPAL の配色の数。CPAL が無ければ 0。
    pub palettes: u16,
    /// 配色の色の数。CPAL が無ければ 0。
    pub entries: u16,
}

/// 両端を含む範囲の並びを、順に並べて重なりと隣り合いをまとめた並び。
///
/// # 契約
/// - 後: 範囲は順で、互いに隣り合わず、覆う符号位置は渡した範囲の和 @test(tests::merged_ranges_cover_the_same_points)
#[must_use]
pub fn merged(mut runs: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    runs.sort_unstable();
    let mut joined: Vec<(u32, u32)> = Vec::new();
    for (first, last) in runs {
        match joined.last_mut() {
            Some((_, end)) if first <= end.saturating_add(1) => *end = (*end).max(last),
            _ => joined.push((first, last)),
        }
    }
    joined
}

/// 形式 12 の対応の表の、グリフが 0 でない符号位置の範囲。
fn groups(table: Reader<'_>) -> Option<Vec<(u32, u32)>> {
    let mut runs = Vec::new();
    for index in 0..usize::try_from(table.u32(12)?).ok()? {
        let at = index.checked_mul(12)?.checked_add(16)?;
        let (first, last) = (table.u32(at)?, table.u32(at.checked_add(4)?)?);
        // 組の初めの字がグリフ 0 なら、その字だけを除く。
        let first = if table.u32(at.checked_add(8)?)? == 0 { first.checked_add(1)? } else { first };
        if first <= last {
            runs.push((first, last));
        }
    }
    Some(runs)
}

/// GSUB の特徴の並びに `tags` のどれかがあるか。
fn listed(gsub: Reader<'_>, tags: &[[u8; 4]]) -> Option<bool> {
    let list = usize::from(gsub.u16(6)?);
    for index in 0..usize::from(gsub.u16(list)?) {
        let at = index.checked_mul(6)?.checked_add(2)?.checked_add(list)?;
        if tags.contains(&gsub.u32(at)?.to_be_bytes()) {
            return Some(true);
        }
    }
    Some(false)
}

impl FontFile {
    /// `face` 番目の面が対応する符号位置の範囲。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、対応の表を読めなければ `None`
    /// - 後: Unicode の全ての面の対応 (cmap の (3, 10) の形式 12) があればその組、無ければ基本の面の対応の、グリフが 0 でない符号位置を [`merged`] した範囲 @test(tests::the_ranges_hold_exactly_the_mapped_characters) @test(sake::guests dwmore::the_default_host_matches_windows)
    #[must_use]
    pub fn unicode_ranges(&self, face: usize) -> Option<Vec<(u32, u32)>> {
        let (face, tables) = self.face_tables(face)?;
        let full = tables.get(*b"cmap").and_then(full_repertoire).filter(|table| table.u16(0) == Some(12));
        let runs = match full {
            Some(table) => groups(table)?,
            None => {
                let mut points = Vec::with_capacity(face.cmap.len());
                for &(point, glyph) in &face.cmap {
                    if glyph != 0 {
                        points.push((point, point));
                    }
                }
                points
            }
        };
        Some(merged(runs))
    }

    /// `face` 番目の面が縦書きの字形の置き換え (GSUB の vert か vrt2) を持つか。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、GSUB を読めなければ `None`
    /// - 後: GSUB の特徴の並びに vert か vrt2 があれば真。GSUB が無ければ偽 @test(tests::vertical_variants_need_a_vertical_feature) @test(sake::guests dwmore::the_default_host_matches_windows)
    #[must_use]
    pub fn vertical_variants(&self, face: usize) -> Option<bool> {
        match self.face_tables(face)?.1.get(*b"GSUB") {
            Some(gsub) => listed(gsub, &[*b"vert", *b"vrt2"]),
            None => Some(false),
        }
    }

    /// `face` 番目の面の色の表。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、CPAL を読めなければ `None`
    /// - 後: CPAL の配色の数と色の数。COLR と CPAL の両方があれば色の書体 @test(tests::colors_follow_the_palette_table) @test(sake::guests dwmore::the_default_host_matches_windows)
    #[must_use]
    pub fn colors(&self, face: usize) -> Option<Colors> {
        let tables = self.face_tables(face)?.1;
        let Some(palette) = tables.get(*b"CPAL") else { return Some(Colors::default()) };
        let colored = tables.get(*b"COLR").is_some();
        Some(Colors { colored, palettes: palette.u16(4)?, entries: palette.u16(2)? })
    }
}

#[cfg(test)]
#[path = "coverage/tests.rs"]
mod tests;
