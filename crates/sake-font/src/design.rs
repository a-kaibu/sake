//! 機械のフォントの面の、em の単位のままの設計の値 (dwrite が IDWriteFontFace で答えるもの): 表の中身・グリフの寸法・輪郭・名前。
//!
//! OpenType の仕様 (Microsoft Learn の hmtx・vhea・vmtx・glyf・name・meta) に従って読む。

use sake_num::{Absent, OrAbsent as _};

use super::sysface::{Face, FontFile, spellings};
use super::ttf::{OutlinePoint, Reader, Tables, glyph_offset, tables_at};
pub mod coverage;
mod tables;
pub use tables::{long_metric, behavior};
use tables::grouped;

/// グリフの設計の寸法 (em の単位)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 送り幅 (hmtx の advanceWidth)。
    pub width: u16,
    /// 輪郭の箱 (xMin・yMin・xMax・yMax)。輪郭の無いグリフは左の余白の位置の空の箱。
    pub bounds: [i16; 4],
    /// 縦の送り (vmtx の advanceHeight)。
    pub height: u16,
    /// 上の余白 (vmtx の topSideBearing)。
    pub top: i16,
}

/// 字の幅の表の中の、一つの字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metric {
    /// 幅を持つ記録の数。
    pub whole: usize,
    /// 字の番号。
    pub index: usize,
}

/// 面 `face` の番号 `index` のグリフの輪郭の箱。`left` は左の余白。
fn boxed(face: &Face, tables: &Tables<'_>, index: usize, left: i16) -> Option<[i16; 4]> {
    let (loca, glyf) = (tables.get(*b"loca")?, tables.get(*b"glyf")?);
    let start = glyph_offset(&loca, index, face.long_offsets)?;
    let end = glyph_offset(&loca, index.checked_add(1)?, face.long_offsets)?;
    let outline = Reader { bytes: glyf.bytes.get(start..end)? };
    Some(if outline.bytes.is_empty() { [left, 0, left, 0] } else { [outline.i16(2)?, outline.i16(4)?, outline.i16(6)?, outline.i16(8)?] })
}

/// vmtx の無い書体の、箱が `bounds` のグリフの縦の送りと上の余白: OS/2 の sTypoAscender と sTypoDescender から。
fn typographic(tables: &Tables<'_>, [_, _, _, high]: [i16; 4]) -> Option<(u16, i16)> {
    let os2 = tables.get(*b"OS/2")?;
    let (ascender, descender) = (os2.i16(68)?, os2.i16(70)?);
    Some((u16::try_from(ascender.checked_sub(descender)?).ok()?, ascender.checked_sub(high)?))
}

/// 表の言語ごとの文字列。
pub type Localized = Vec<(u16, Vec<u16>)>;

impl FontFile {
    /// `face` 番目の面の目録。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、目録を読めなければ `None`
    /// - 後: 面の表の目録 @test(the_extents_follow_the_tables)
    fn face_tables(&self, face: usize) -> Option<(&Face, Tables<'_>)> {
        let face = self.faces.get(face)?;
        Some((face, tables_at(&self.bytes, face.directory)?))
    }

    /// `face` 番目の面の表 `tag` の中身。
    ///
    /// # 契約
    /// - 拒む: 面か表が無ければ `None`
    /// - 後: 表のバイト列 @test(sake::guests dwface::the_default_host_matches_windows)
    #[must_use]
    pub fn table(&self, face: usize, tag: [u8; 4]) -> Option<&[u8]> {
        Some(self.face_tables(face)?.1.get(tag)?.bytes)
    }

    /// `face` 番目の面の、グリフ `glyph` の設計の寸法。
    ///
    /// # 契約
    /// - 拒む: 面かグリフを読めないか、vmtx があって vhea が読めないか、vmtx が無くて OS/2 が読めなければ `None`
    /// - 後: hmtx と vmtx の送り、glyf の箱、vmtx の余白。vmtx の無い書体の縦の送りは OS/2 の活字の上端と下端の差で、上の余白は上端から箱の上までの長さ。長さ 0 のグリフの箱は、左の余白の位置の空 @test(the_extents_follow_the_tables) @test(a_font_without_vertical_metrics_uses_the_typographic_ones) @test(sake::guests dwface::the_default_host_matches_windows)
    #[must_use]
    pub fn extent(&self, face: usize, glyph: u16) -> Option<Extent> {
        let (face, tables) = self.face_tables(face)?;
        let index = usize::from(glyph);
        let (width, left) = long_metric(tables.get(*b"hmtx")?, Metric { whole: usize::from(tables.get(*b"hhea")?.u16(34)?), index })?;
        let bounds = boxed(face, &tables, index, left)?;
        let (height, top) = match tables.get(*b"vmtx") {
            Some(vertical) => long_metric(vertical, Metric { whole: usize::from(tables.get(*b"vhea")?.u16(34)?), index })?,
            None => typographic(&tables, bounds)?,
        };
        Some(Extent { width, bounds, height, top })
    }

    /// `face` 番目の面の、グリフ `glyph` の輪郭の箱 (左・下・右・上)。縦の表の無い書体でも読める。
    ///
    /// # 契約
    /// - 拒む: 面かグリフを読めなければ `None`
    /// - 後: glyf の箱。長さ 0 のグリフは、左の余白の位置の空 @test(sake::guests dwsign::the_default_host_matches_windows) @test(sake::guests dwface::the_default_host_matches_windows)
    #[must_use]
    pub fn ink(&self, face: usize, glyph: u16) -> Option<[i16; 4]> {
        let (face, tables) = self.face_tables(face)?;
        let index = usize::from(glyph);
        let (_, left) = long_metric(tables.get(*b"hmtx")?, Metric { whole: usize::from(tables.get(*b"hhea")?.u16(34)?), index })?;
        boxed(face, &tables, index, left)
    }

    /// `face` 番目の面の、グリフ `glyph` の輪郭 (制御点も、em の単位)。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、輪郭を読めないか、複合のグリフなら `None`
    /// - 後: 輪郭ごとの点。長さ 0 のグリフは輪郭なし @test(sake::guests dwoutline::the_default_host_matches_windows)
    #[must_use]
    pub fn design_contours(&self, face: usize, glyph: u16) -> Option<Vec<Vec<OutlinePoint>>> {
        self.contours(self.faces.get(face)?, glyph)
    }

    /// `face` 番目の面の名前表の、番号 `id` の (3, 1) の綴り。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、名前表を読めなければ `None`
    /// - 後: 名前表の順の (言語・綴り) @test(sake::guests dwfont::the_default_host_matches_windows)
    #[must_use]
    pub fn strings(&self, face: usize, id: u16) -> Option<Localized> {
        let names = self.face_tables(face)?.1.get(*b"name")?;
        Some(spellings(names, id..=id)?.into_iter().map(|spelling| (spelling.language, spelling.units)).collect())
    }

    /// `face` 番目の面の、符号位置 `point` のグリフの番号。
    ///
    /// # 契約
    /// - 拒む: 面が無ければ `None`
    /// - 後: Unicode の全ての面の対応 (cmap の (3, 10) の形式 12) があればその番号、無ければ基本の面の対応の番号。どちらにも無い文字は 0 @test(sake::guests dwface::the_default_host_matches_windows)
    #[must_use]
    pub fn glyph(&self, face: usize, point: u32) -> Option<u16> {
        let (face, tables) = self.face_tables(face)?;
        if let Some(found) = tables.get(*b"cmap").and_then(|cmap| grouped(cmap, point)) {
            return Some(found);
        }
        Some(face.cmap.binary_search_by_key(&point, |&(known, _)| known).ok().and_then(|at| face.cmap.get(at)).map(|&(_, glyph)| glyph).absent(Absent::PastEnd, 0))
    }

    /// 初めの面の head の表の変更の時刻 (FILETIME)。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、head を読めないか、FILETIME に収まらなければ `None`
    /// - 後: 1904 年からの秒を、1601 年からの 100 ナノ秒にした数 @test(sake::guests dwobj::the_default_host_matches_windows)
    #[must_use]
    pub fn modified(&self) -> Option<u64> {
        /// 1601 年から 1904 年までの秒。
        const EPOCHS: u64 = 9_561_628_800;
        let head = self.face_tables(0)?.1.get(*b"head")?;
        let seconds = (u64::from(head.u32(28)?) << 32) | u64::from(head.u32(32)?);
        seconds.checked_add(EPOCHS)?.checked_mul(10_000_000)
    }

    /// `face` 番目の面の meta の表の、`tag` の並び (コンマで区切った字句)。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、meta の表を読めなければ `None`
    /// - 後: 表の順の、前後の空白を除いた字句。meta に `tag` が無ければ空 @test(sake::guests dwfont::the_default_host_matches_windows)
    #[must_use]
    pub fn script_tags(&self, face: usize, tag: [u8; 4]) -> Option<Vec<String>> {
        let Some(meta) = self.face_tables(face)?.1.get(*b"meta") else { return Some(Vec::new()) };
        for index in 0..usize::try_from(meta.u32(12)?).ok()? {
            let at = index.checked_mul(12)?.checked_add(16)?;
            if meta.u32(at)? != u32::from_be_bytes(tag) {
                continue;
            }
            let start = usize::try_from(meta.u32(at.checked_add(4)?)?).ok()?;
            let length = usize::try_from(meta.u32(at.checked_add(8)?)?).ok()?;
            let text = core::str::from_utf8(meta.bytes.get(start..start.checked_add(length)?)?).ok()?;
            return Some(text.split(',').map(|word| word.trim().to_owned()).collect());
        }
        Some(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::super::ttf::Reader;
    use super::{behavior, grouped, long_metric};
    use proptest::prelude::*;
    use crate::sysface::FontFile;

    /// 長い欄の後ろのグリフは最後の送りと、続く余白。
    #[test]
    fn the_extents_follow_the_tables() {
        let table = Reader { bytes: &[0, 10, 0xFF, 0xFE, 0, 20, 0, 2, 0, 3, 0xFF, 0xFC] };
        assert_eq!([0, 1, 2, 3, 4].map(|index| long_metric(table, super::Metric { whole: 2, index })), [Some((10, -2)), Some((20, 2)), Some((20, 3)), Some((20, -4)), None]);
        assert_eq!(long_metric(table, super::Metric { whole: 0, index: 0 }), None);
    }

    /// 組の範囲の符号位置だけが、組の初めの番号からのグリフになる。
    #[test]
    fn the_groups_map_characters() {
        let words: [u32; 13] = [1, 0x0003_000A, 12, 0x000C_0000, 40, 0, 2, 0x20, 0x22, 5, 0x2_0000, 0x2_0000, 9];
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        let map = |bytes: &[u8], point| grouped(Reader { bytes }, point);
        assert_eq!([0x1F, 0x20, 0x22, 0x23, 0x2_0000, 0x2_0001].map(|point| map(&bytes, point)), [Some(0), Some(5), Some(7), Some(0), Some(9), Some(0)]);
        let mut other = bytes;
        if let Some(format) = other.get_mut(13) {
            *format = 4;
        }
        assert_eq!(map(&other, 0x20), None);
    }

    /// 大きさは、上限が足りる初めの行に入る。
    #[test]
    fn the_ranges_give_their_behavior() {
        let table = [0, 1, 0, 2, 0, 9, 0, 10, 0, 20, 0, 5];
        assert_eq!([0, 9, 10, 20, 21].map(|pixels| behavior(&table, pixels)), [Some(10), Some(10), Some(5), Some(5), None]);
        assert_eq!(behavior(&[0, 1], 9), None);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        /// 長い欄のグリフはその送りと余白、後ろは最後の送りと続く余白。
        #[test]
        fn long_metrics_follow_the_two_lists(long in proptest::collection::vec(any::<(u16, i16)>(), 1..6), short in proptest::collection::vec(any::<i16>(), 0..6), index in 0_usize..14) {
            let mut bytes: Vec<u8> = long.iter().flat_map(|(advance, bearing)| advance.to_be_bytes().into_iter().chain(bearing.to_be_bytes())).collect();
            bytes.extend(short.iter().flat_map(|bearing| bearing.to_be_bytes()));
            let expected = long.get(index).copied().or_else(|| Some((long.last()?.0, *short.get(index.checked_sub(long.len())?)?)));
            prop_assert_eq!(long_metric(Reader { bytes: &bytes }, super::Metric { whole: long.len(), index }), expected);
        }

        /// 上限が大きさ以上の初めの行の印。
        #[test]
        fn the_first_range_that_reaches_the_size_wins(rows in proptest::collection::vec(any::<(u16, u16)>(), 0..6), pixels in any::<u16>()) {
            let mut words = vec![1, u16::try_from(rows.len()).unwrap()];
            words.extend(rows.iter().flat_map(|row| [row.0, row.1]));
            let table: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
            prop_assert_eq!(behavior(&table, pixels), rows.iter().find(|row| pixels <= row.0).map(|row| row.1));
        }
    }

    /// vmtx の無い Segoe UI の縦の寸法は、OS/2 の活字の上端と下端から (guest/dwadvance の .notdef と空の字)。
    #[test]
    fn a_font_without_vertical_metrics_uses_the_typographic_ones() {
        let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
        let notdef = file.extent(0, 0).unwrap();
        assert_eq!((notdef.height, notdef.top), (1922, 93));
        let empty = file.extent(0, 1).unwrap();
        assert_eq!((empty.height, empty.top), (1922, 1491));
    }

    /// msgothic.ttc のバイト列。
    fn gothic() -> Vec<u8> {
        sake_testkit::machine_font("msgothic.ttc").unwrap().clone()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// 途中で切れたファイルは、読めないか、全体と同じ答え。
        #[test]
        fn a_cut_file_answers_nothing_or_the_same(kept in 0_usize..1024, glyph in any::<u16>(), tag in any::<[u8; 4]>()) {
            let whole = gothic();
            let full = FontFile::parse(&whole).unwrap();
            let Some(cut) = FontFile::parse(&whole[..whole.len().strict_div(1024).strict_mul(kept)]) else { return Ok(()) };
            prop_assert!(cut.extent(0, glyph).is_none_or(|found| Some(found) == full.extent(0, glyph)));
            prop_assert!(cut.strings(0, 1).is_none_or(|found| Some(found) == full.strings(0, 1)));
            prop_assert!(cut.modified().is_none_or(|found| Some(found) == full.modified()));
            prop_assert!(cut.script_tags(0, tag).is_none_or(|found| Some(found) == full.script_tags(0, tag)));
        }

        /// 字の箱は、設計の輪郭の全ての点を含む。
        #[test]
        fn the_box_holds_every_design_point(glyph in any::<u16>()) {
            let file = FontFile::parse(&gothic()).unwrap();
            let (Some(extent), Some(contours)) = (file.extent(0, glyph), file.design_contours(0, glyph)) else { return Ok(()) };
            let [left, bottom, right, top] = extent.bounds;
            prop_assert!(contours.iter().flatten().all(|point| (left..=right).contains(&point.x) && (bottom..=top).contains(&point.y)));
        }
    }
}
