//! TrueType のフォントの読み出し。AddFontMemResourceEx で渡されるフォントのバイト列を読む。
//!
//! 読む表: head・hhea・maxp・hmtx・OS/2・post・loca・glyf (単純なグリフ。複合は断る)・name・cmap
//! ((3, 10)・(3, 1)・(3, 0) の順で拾う。形式 4)。OpenType の仕様 (Microsoft Learn) に従う。
//! バイト列は全てビッグエンディアン。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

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

/// 詰め幅を書いた表。
#[derive(Clone, Copy, Debug)]
pub struct Kerning<'a> {
    /// GPOS の表。
    pub gpos: Option<&'a [u8]>,
    /// GDEF の表。
    pub gdef: Option<&'a [u8]>,
    /// 古い形の kern の表があるか。
    pub pairs: bool,
}

/// `dir` の位置の表の目録の書体の、詰め幅を書いた表。
///
/// # 契約
/// - 拒む: [`tables_at`] が読めなければ `None`
/// - 後: GPOS と GDEF の表と、kern の表があるか @test(kerning_tables_are_found_by_tag) @test(sake::guests uspshape::the_default_host_matches_windows)
#[must_use]
pub fn kerning_at(bytes: &[u8], dir: usize) -> Option<Kerning<'_>> {
    let tables = tables_at(bytes, dir)?;
    let table = |tag| tables.get(tag).map(|found| found.bytes);
    Some(Kerning { gpos: table(*b"GPOS"), gdef: table(*b"GDEF"), pairs: tables.get(*b"kern").is_some() })
}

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

/// 輪郭の点 (em の単位、y は上向き)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutlinePoint {
    /// 横。
    pub x: i16,
    /// 縦。
    pub y: i16,
    /// 曲線の上の点か (偽なら制御点)。
    pub on: bool,
}

/// 単純なグリフの外枠 (xMin, yMin, xMax, yMax) と輪郭。
type Outline = ((i16, i16, i16, i16), Vec<Vec<OutlinePoint>>);

/// 単純なグリフの読み出し: 境界の矩形と、輪郭の曲線の上の点。
fn simple_glyph(bytes: &[u8]) -> Option<Glyph> {
    let (bbox, contours) = outline(bytes)?;
    let mut curves = Vec::with_capacity(contours.len());
    for contour in contours {
        let mut on = Vec::new();
        for point in contour {
            if point.on {
                on.push((point.x, point.y));
            }
        }
        curves.push(on);
    }
    Some((bbox, curves))
}

/// 一つの軸の座標の列: 点ごとの印 `flags` の (1 バイトの差か, 正か前と同じか) の二つのビット `marks` で差を読んで足していく。
///
/// # 契約
/// - 拒む: 差を読めなければ `None`
/// - 後: 点ごとの座標と、読み終えた位置 @test(the_outlines_keep_their_control_points)
fn coordinates(r: &Reader<'_>, mut at: usize, flags: &[u8], marks: (u8, u8)) -> Option<(Vec<i16>, usize)> {
    let mut out = Vec::with_capacity(flags.len());
    let mut value = 0i16;
    for flag in flags {
        let same = flag & marks.1 != 0;
        let delta = if flag & marks.0 != 0 {
            let size = i16::from(*r.bytes.get(at)?);
            at = at.checked_add(1)?;
            if same { size } else { size.checked_neg()? }
        } else if same {
            0
        } else {
            let wide = r.i16(at)?;
            at = at.checked_add(2)?;
            wide
        };
        value = value.wrapping_add(delta);
        out.push(value);
    }
    Some((out, at))
}

/// 単純なグリフの輪郭の点を復元する。
///
/// # 契約
/// - 前: `bytes` はグリフのバイト列
/// - 拒む: 複合か、読めない並びなら `None`
/// - 後: 境界の矩形と輪郭ごとの点の並び (制御点も) @test(the_outlines_keep_their_control_points)
#[must_use]
pub fn outline(bytes: &[u8]) -> Option<Outline> {
    let r = Reader { bytes };
    let contours = r.i16(0)?;
    if contours < 0 {
        return None;
    }
    let bbox = (r.i16(2)?, r.i16(4)?, r.i16(6)?, r.i16(8)?);
    let count = usize::try_from(contours).ok()?;
    let mut ends = Vec::new();
    for i in 0..count {
        ends.push(usize::from(r.u16(10usize.checked_add(i.checked_mul(2)?)?)?));
    }
    let points = match ends.last() {
        Some(last) => last.checked_add(1)?,
        None => 0,
    };
    let mut at = 10usize.checked_add(count.checked_mul(2)?)?;
    // 命令のバイト列を読み飛ばす。
    let instructions = usize::from(r.u16(at)?);
    at = at.checked_add(2)?.checked_add(instructions)?;
    // 印: 書き手のフォントは全て on-curve・繰り返しなし・16 ビットの差 (1)。
    let mut flags = Vec::new();
    let mut read = at;
    while flags.len() < points {
        let flag = *bytes.get(read)?;
        read = read.checked_add(1)?;
        let repeat = if flag & 8 != 0 {
            let n = *bytes.get(read)?;
            read = read.checked_add(1)?;
            usize::from(n)
        } else {
            0
        };
        for _ in 0..=repeat {
            flags.push(flag);
        }
    }
    flags.truncate(points);
    at = read;
    let (xs, at) = coordinates(&r, at, &flags, (0x02, 0x10))?;
    let (ys, _) = coordinates(&r, at, &flags, (0x04, 0x20))?;
    let mut out = Vec::new();
    let mut start = 0usize;
    for end in &ends {
        let mut contour = Vec::new();
        for i in start..=(*end) {
            let (Some(&px), Some(&py)) = (xs.get(i), ys.get(i)) else {
                return None;
            };
            let on = flags.get(i).copied()? & 1 != 0;
            contour.push(OutlinePoint { x: px, y: py, on });
        }
        out.push(contour);
        start = end.checked_add(1)?;
    }
    Some((bbox, out))
}

/// 単純なグリフの命令の列。
///
/// # 契約
/// - 前: `bytes` は複合でないグリフのバイト列
/// - 拒む: 命令の列を読めなければ `None`
/// - 後: 輪郭の終わりの番号の後の instructionLength バイト @test(the_packed_coordinates_are_decoded)
#[must_use]
pub fn instructions(bytes: &[u8]) -> Option<&[u8]> {
    let r = Reader { bytes };
    let at = usize::try_from(r.i16(0)?).ok()?.checked_mul(2)?.checked_add(10)?;
    let from = at.checked_add(2)?;
    bytes.get(from..from.checked_add(usize::from(r.u16(at)?))?)
}

/// 複合のグリフの一つの部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 部品のグリフの番号。
    pub glyph: u16,
    /// 置く位置 (em の単位)。
    pub offset: [i16; 2],
    /// 横と縦の倍率 (2.14)。
    pub scale: [i16; 2],
    /// 位置を画素の境に丸めるか (ROUND_XY_TO_GRID)。
    pub round: bool,
    /// 複合の字の送り幅の両端をこの部品のものにするか (USE_MY_METRICS)。
    pub own_metrics: bool,
}

/// 複合のグリフ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composite<'a> {
    /// 境界の矩形の左の端。
    pub left: i16,
    /// 部品の並び。
    pub parts: Vec<Part>,
    /// 全体の命令。
    pub code: &'a [u8],
}

/// 複合のグリフを読む。
///
/// # 契約
/// - 拒む: 単純なグリフか、読めない並びか、点を合わせて置く部品か、2 行 2 列の行列を持つ部品なら `None`
/// - 後: 部品の並びと、WE_HAVE_INSTRUCTIONS なら続く命令 @test(the_composite_parts_keep_their_places)
#[must_use]
pub fn composite(bytes: &[u8]) -> Option<Composite<'_>> {
    let r = Reader { bytes };
    if r.i16(0)? >= 0 {
        return None;
    }
    let left = r.i16(2)?;
    let mut parts = Vec::new();
    let mut at = 10_usize;
    loop {
        let flags = r.u16(at)?;
        let glyph = r.u16(at.checked_add(2)?)?;
        at = at.checked_add(4)?;
        // ARGS_ARE_XY_VALUES。
        (flags & 0x0002 != 0 && flags & 0x0080 == 0).then_some(())?;
        let offset = if flags & 0x0001 == 0 {
            let [x, y] = *bytes.get(at..at.checked_add(2)?)?.first_chunk()?;
            at = at.checked_add(2)?;
            [i16::from(x.cast_signed()), i16::from(y.cast_signed())]
        } else {
            let words = [r.i16(at)?, r.i16(at.checked_add(2)?)?];
            at = at.checked_add(4)?;
            words
        };
        let scale = if flags & 0x0008 != 0 {
            let both = r.i16(at)?;
            at = at.checked_add(2)?;
            [both, both]
        } else if flags & 0x0040 != 0 {
            let each = [r.i16(at)?, r.i16(at.checked_add(2)?)?];
            at = at.checked_add(4)?;
            each
        } else {
            [0x4000, 0x4000]
        };
        parts.push(Part { glyph, offset, scale, round: flags & 0x0004 != 0, own_metrics: flags & 0x0200 != 0 });
        // MORE_COMPONENTS。
        if flags & 0x0020 == 0 {
            let code = if flags & 0x0100 == 0 {
                &[][..]
            } else {
                let from = at.checked_add(2)?;
                bytes.get(from..from.checked_add(usize::from(r.u16(at)?))?)?
            };
            return Some(Composite { left, parts, code });
        }
    }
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

/// 長形式はバイト単位、短形式は 2 バイト単位で格納された位置をバイト単位にそろえる。
#[must_use]
pub fn glyph_offset(loca: &Reader<'_>, index: usize, long: bool) -> Option<usize> {
    if long {
        usize::try_from(loca.u32(index.checked_mul(4)?)?).ok()
    } else {
        usize::from(loca.u16(index.checked_mul(2)?)?).checked_mul(2)
    }
}

/// 番号順のグリフ。表がない場合と長さ 0 のグリフは輪郭なし。
fn outlines(list: &Tables<'_>, count: u16, long: bool) -> Option<Vec<Option<Glyph>>> {
    let count = usize::from(count);
    let (Some(loca), Some(glyf)) = (list.get(*b"loca"), list.get(*b"glyf")) else {
        return Some(vec![None; count]);
    };
    let mut glyphs = Vec::with_capacity(count);
    if count == 0 {
        return Some(glyphs);
    }
    // ひとつ前の終端が次の始端。各位置は一度だけ読む。
    let mut start = glyph_offset(&loca, 0, long)?;
    for i in 1..=count {
        let end = glyph_offset(&loca, i, long)?;
        let glyph = if start == end { None } else { Some(simple_glyph(glyf.bytes.get(start..end)?)?) };
        glyphs.push(glyph);
        start = end;
    }
    Some(glyphs)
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

#[cfg(test)]
mod tests;
