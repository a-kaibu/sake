//! TrueType のフォントの読み出し。AddFontMemResourceEx で渡されるフォントのバイト列を読む。
//!
//! 読む表: head・hhea・maxp・hmtx・OS/2・post・loca・glyf (単純なグリフ。複合は断る)・name・cmap
//! ((3, 10)・(3, 1)・(3, 0) の順で拾う。形式 4)。OpenType の仕様 (Microsoft Learn) に従う。
//! バイト列は全てビッグエンディアン。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
mod outlines;
pub use outlines::{OutlinePoint, outline, instructions, Part, Composite, composite, glyph_offset};
use outlines::outlines;
mod map;
pub use map::{character_map, segments, glyph_of};

/// OS/2 表の読む欄。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Os2 {
    /// xAvgCharWidth。
    pub avg: i16,
    /// usWinAscent。
    pub win_ascent: u16,
    /// usWinDescent。
    pub win_descent: u16,
    /// ulCodePageRange1 の bit 17 (cp932) が立っているか。
    pub cp932: bool,
    /// usWeightClass。
    pub weight: u16,
    /// PANOSE の bFamilyType と bSerifStyle。
    pub panose: super::sysface::Panose,
    /// usFirstCharIndex と usLastCharIndex。
    pub char_range: super::sysface::CharRange,
}

/// 読んだフォント。
/// グリフ: 外枠と輪郭ごとの点の列。
pub type Glyph = ((i16, i16, i16, i16), Vec<Vec<(i16, i16)>>);

/// 読んだ TrueType のフォント。
#[derive(Debug, Default, PartialEq, Eq, Save)]
pub struct Ttf {
    /// head の unitsPerEm。
    pub upm: u16,
    /// head の xMin・yMin・xMax・yMax。
    pub head_box: (i16, i16, i16, i16),
    /// hhea の ascender・descender・lineGap。
    pub hhea: Option<(i16, i16, i16)>,
    /// hhea の minLeftSideBearing。
    pub left_bearing: Option<i16>,
    /// maxp の numGlyphs。
    pub num_glyphs: u16,
    /// OS/2 表。
    pub os2: Option<Os2>,
    /// post の isFixedPitch。
    pub fixed_pitch: bool,
    /// hmtx の各グリフの advance。
    pub advances: Vec<u16>,
    /// glyf のグリフ: 境界の矩形と輪郭 (on-curve の点だけ。書き手の作るフォントは曲がらない)。
    pub glyphs: Vec<Option<Glyph>>,

    /// cmap の対応 (Unicode の符号位置からグリフの番号)。
    pub cmap: Vec<(u32, u16)>,
    /// 名前 1 (ファミリ。UTF-16 のまま保持)。
    pub family: Vec<u16>,
}

impl Clone for Ttf {
    fn clone(&self) -> Self {
        Ttf {
            upm: self.upm,
            head_box: self.head_box,
            hhea: self.hhea,
            left_bearing: self.left_bearing,
            num_glyphs: self.num_glyphs,
            os2: self.os2,
            fixed_pitch: self.fixed_pitch,
            advances: self.advances.clone(),
            glyphs: self.glyphs.clone(),
            cmap: self.cmap.clone(),
            family: self.family.clone(),
        }
    }
}

/// ビッグエンディアンの読み出し。
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    /// 読むバイト列。
    pub bytes: &'a [u8],
}

impl Reader<'_> {
    /// ビッグエンディアンの u16 を読む。
    #[must_use]
    pub fn u16(&self, at: usize) -> Option<u16> {
        let pair: [u8; 2] = self.bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(u16::from_be_bytes(pair))
    }

    /// ビッグエンディアンの i16 を読む。
    #[must_use]
    pub fn i16(&self, at: usize) -> Option<i16> {
        Some(i16::from_be_bytes(self.u16(at)?.to_be_bytes()))
    }

    /// ビッグエンディアンの u32 を読む。
    #[must_use]
    pub fn u32(&self, at: usize) -> Option<u32> {
        let quad: [u8; 4] = self.bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(u32::from_be_bytes(quad))
    }
}

/// 表のバイト列はフォント本体から借りる。一覧の順序は重複したタグの選択に使う。
pub struct Tables<'a> {
    entries: Vec<([u8; 4], usize, &'a [u8])>,
}

impl<'a> Tables<'a> {
    /// # 契約
    /// - 拒む: 指定したタグの表がなければ `None`
    /// - 後: 一覧で最初にタグの合う表を読む Reader @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub fn get(&self, tag: [u8; 4]) -> Option<Reader<'a>> {
        for &(key, _, bytes) in &self.entries {
            if key == tag {
                return Some(Reader { bytes });
            }
        }
        None
    }

    /// 指定したタグの表の、ファイルの頭からの位置。
    ///
    /// # 契約
    /// - 拒む: 指定したタグの表がなければ `None`
    /// - 後: 一覧で最初にタグの合う表の位置 @test(the_linear_sizes_are_read)
    #[must_use]
    pub fn position(&self, tag: [u8; 4]) -> Option<usize> {
        self.entries.iter().find(|entry| entry.0 == tag).map(|entry| entry.1)
    }
}

/// 表の一覧: (タグ、表のバイト列) の並び。
fn tables(bytes: &[u8]) -> Option<Tables<'_>> {
    tables_at(bytes, 0)
}

/// `dir` の位置の表の目録 (TTC の面は目録をファイルの途中に持ち、表の位置はファイルの頭から数える) の表の一覧。
///
/// # 契約
/// - 拒む: 版 0x00010000 の目録か一覧を読めなければ `None`
/// - 後: 表のタグとバイト列 (ファイルの頭から数えた位置) の並び @test(the_collection_faces_are_named_in_every_language)
#[must_use]
pub fn tables_at(bytes: &[u8], dir: usize) -> Option<Tables<'_>> {
    let r = Reader { bytes };
    if r.u32(dir)? != 0x0001_0000 {
        return None;
    }
    let count = usize::from(r.u16(dir.checked_add(4)?)?);
    let mut out = Vec::new();
    for i in 0..count {
        let at = dir.checked_add(12)?.checked_add(i.checked_mul(16)?)?;
        let tag: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        let offset = usize::try_from(r.u32(at.checked_add(8)?)?).ok()?;
        let length = usize::try_from(r.u32(at.checked_add(12)?)?).ok()?;
        out.push((tag, offset, bytes.get(offset..offset.checked_add(length)?)?));
    }
    Some(Tables { entries: out })
}

/// hmtx は numberOfHMetrics までは幅と左余白の組、以降は左余白だけを持つ。
fn horizontal_advances(hhea: &Reader<'_>, hmtx: Reader<'_>, count: u16) -> Option<Vec<u16>> {
    let metrics = hhea.u16(34)?.min(count);
    let mut widths = Vec::with_capacity(usize::from(count));
    for g in 0..metrics {
        widths.push(hmtx.u16(usize::from(g).checked_mul(4)?)?);
    }
    if metrics < count {
        widths.resize(usize::from(count), *widths.last()?);
    }
    Some(widths)
}

/// フォントのバイト列を読む。
///
/// # 契約
/// - 拒む: TrueType でない、読めない表、複合のグリフがあれば `None`
/// - 後: 読んだフォント @test(sake::guests gdifont::the_default_host_matches_windows)
#[must_use]
pub fn parse(bytes: &[u8]) -> Option<Ttf> {
    let list = tables(bytes)?;
    let head = list.get(*b"head")?;
    if head.u32(12)? != 0x5F0F_3CF5 {
        return None;
    }
    let upm = head.u16(18)?;
    let head_box = (head.i16(36)?, head.i16(38)?, head.i16(40)?, head.i16(42)?);
    let long_loca = head.i16(50)? == 1;
    let declared = list.get(*b"maxp")?.u16(4)?;
    let header = list.get(*b"hhea");
    let hhea = match &header {
        Some(h) => Some((h.i16(4)?, h.i16(6)?, h.i16(8)?)),
        None => None,
    };
    let (num_glyphs, advances) = match (&header, list.get(*b"hmtx")) {
        (Some(h), Some(metrics)) => (declared, horizontal_advances(h, metrics, declared)?),
        _ => (0, Vec::new()),
    };
    let os2 = match list.get(*b"OS/2") {
        Some(os2) => Some(Os2 {
            avg: os2.i16(2)?,
            win_ascent: os2.u16(74)?,
            win_descent: os2.u16(76)?,
            cp932: os2.u32(78).absent(Absent::PastEnd, 0) & 0x0002_0000 != 0,
            weight: os2.u16(4)?,
            panose: super::sysface::Panose { family: *os2.bytes.get(32)?, serif: *os2.bytes.get(33)?, proportion: *os2.bytes.get(35)? },
            char_range: super::sysface::CharRange { first: os2.u16(64)?, last: os2.u16(66)? },
        }),
        None => None,
    };
    let fixed_pitch = match list.get(*b"post") {
        Some(post) => post.u32(12)? != 0,
        None => false,
    };
    let glyphs = outlines(&list, num_glyphs, long_loca)?;
    let family = match list.get(*b"name") {
        Some(name) => super::sysface::family_names(name)?.english,
        None => Vec::new(),
    };
    let cmap = match list.get(*b"cmap") {
        Some(cmap) => character_map(cmap)?,
        None => Vec::new(),
    };
    Some(Ttf { upm, head_box, hhea, left_bearing: header.as_ref().and_then(|header| header.i16(12)), num_glyphs, os2, fixed_pitch, advances, glyphs, cmap, family })
}

#[cfg(test)]
mod tests;
