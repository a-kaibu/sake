//! TrueType のフォントの読み出し。AddFontMemResourceEx で渡されるフォントのバイト列を読む。
//!
//! 読む表: head・hhea・maxp・hmtx・OS/2・post・loca・glyf (単純なグリフ。複合は断る)・name・cmap
//! ((3, 10)・(3, 1)・(3, 0) の順で拾う。形式 4)。OpenType の仕様 (Microsoft Learn) に従う。
//! バイト列は全てビッグエンディアン。

/// OS/2 表の読む欄。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Os2 {
    /// xAvgCharWidth。
    pub avg: i16,
    /// usWinAscent。
    pub win_ascent: u16,
    /// usWinDescent。
    pub win_descent: u16,
    /// ulCodePageRange1 の bit 17 (cp932) が立っているか。
    pub cp932: bool,
}

/// 読んだフォント。
/// グリフ: 外枠と輪郭ごとの点の列。
pub type Glyph = ((i16, i16, i16, i16), Vec<Vec<(i16, i16)>>);

/// 読んだ TrueType のフォント。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ttf {
    /// head の unitsPerEm。
    pub upm: u16,
    /// head の xMin・yMin・xMax・yMax。
    pub head_box: (i16, i16, i16, i16),
    /// hhea の ascender・descender・lineGap。
    pub hhea: Option<(i16, i16, i16)>,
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
    /// プラットフォーム 3 の全ての言語の名前 1 (ファミリ。UTF-16 のまま保持。0x409 のものは family と同じ)。
    pub families: Vec<Vec<u16>>,
    /// EBLC/EBDT の埋め込みのビットマップの打ち込み (あれば)。
    pub bitmaps: Option<super::ebdt::Bitmaps>,
}

impl Clone for Ttf {
    fn clone(&self) -> Self {
        Ttf {
            upm: self.upm,
            head_box: self.head_box,
            hhea: self.hhea,
            num_glyphs: self.num_glyphs,
            os2: self.os2,
            fixed_pitch: self.fixed_pitch,
            advances: self.advances.clone(),
            glyphs: self.glyphs.clone(),
            cmap: self.cmap.clone(),
            family: self.family.clone(),
            families: self.families.clone(),
            bitmaps: self.bitmaps.clone(),
        }
    }
}

/// ビッグエンディアンの読み出し。
pub(super) struct Reader<'a> {
    /// 読むバイト列。
    pub(super) bytes: &'a [u8],
}

impl Reader<'_> {
    /// ビッグエンディアンの u16 を読む。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 読めれば値
    pub(super) fn u16(&self, at: usize) -> Option<u16> {
        let pair: [u8; 2] = self.bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(u16::from_be_bytes(pair))
    }

    /// ビッグエンディアンの i16 を読む。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 読めれば値
    fn i16(&self, at: usize) -> Option<i16> {
        Some(i16::from_be_bytes(self.u16(at)?.to_be_bytes()))
    }

    /// ビッグエンディアンの u32 を読む。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 読めれば値
    pub(super) fn u32(&self, at: usize) -> Option<u32> {
        let quad: [u8; 4] = self.bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(u32::from_be_bytes(quad))
    }
}

/// 表のバイト列はフォント本体から借りる。一覧の順序は重複したタグの選択に使う。
struct Tables<'a> {
    entries: Vec<([u8; 4], &'a [u8])>,
}

impl Tables<'_> {
    /// # 契約
    /// - 拒む: 指定したタグの表がなければ `None`
    /// - 後: 一覧で最初にタグの合う表を読む Reader @test(sake::guests gdifont::the_default_host_matches_windows)
    fn get(&self, tag: [u8; 4]) -> Option<Reader<'_>> {
        for &(key, bytes) in &self.entries {
            if key == tag {
                return Some(Reader { bytes });
            }
        }
        None
    }
}

/// フォントの面の位置の並び。ただの TrueType なら [0]、TTC なら各面の位置。
///
/// 篩型で絞らない: バイト列は任意のファイルの並び
///
/// # 契約
/// - 拒む: 見出しを読めなければ `None`
/// - 後: TrueType なら [0]。TTC (ttcf) なら面ごとのディレクトリの位置の並び
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&[u8]) -> Option<Vec<usize>>)]
fn face_offsets(bytes: &[u8]) -> Option<Vec<usize>> {
    let r = Reader { bytes };
    if r.u32(0)? == 0x0001_0000 {
        return Some(vec![0]);
    }
    if r.u32(0)? != 0x7474_6366 {
        return None;
    }
    let count = usize::try_from(r.u32(8)?).ok()?;
    let mut offsets = Vec::new();
    for i in 0..count {
        offsets.push(usize::try_from(r.u32(12usize.checked_add(i.checked_mul(4)?)?)?).ok()?);
    }
    Some(offsets)
}

/// 表の一覧: (タグ、表のバイト列) の並び。
///
/// 篩型で絞らない: バイト列は任意のファイルの並び
///
/// # 契約
/// - 前: `base` はフォントの面のディレクトリの位置 (ただの TrueType なら 0)
/// - 拒む: ヘッダか一覧を読めなければ `None`
/// - 後: 表のタグとバイト列の並び。表の位置はファイルの先頭から (TTC でも絶対)
#[flux_rs::sig(fn(&[u8], usize) -> Option<Tables>)]
fn tables_at(bytes: &[u8], base: usize) -> Option<Tables<'_>> {
    let r = Reader { bytes };
    if r.u32(base)? != 0x0001_0000 {
        return None;
    }
    let count = usize::from(r.u16(base.checked_add(4)?)?);
    let mut out = Vec::new();
    for i in 0..count {
        let at = base.checked_add(12usize.checked_add(i.checked_mul(16)?)?)?;
        let tag: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        let offset = usize::try_from(r.u32(at.checked_add(8)?)?).ok()?;
        let length = usize::try_from(r.u32(at.checked_add(12)?)?).ok()?;
        out.push((tag, bytes.get(offset..offset.checked_add(length)?)?));
    }
    Some(Tables { entries: out })
}

/// cmap の形式 4 の読み出し: 符号位置からグリフの番号への対応。
///
/// # 契約
/// - 前: `bytes` は形式 4 の部分表
/// - 拒む: 読めなければ `None`
/// - 後: 対応の並び (符号位置順)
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

/// 単純なグリフの読み出し: 輪郭の点 (on-curve だけ) を復元する。
///
/// # 契約
/// - 前: `bytes` はグリフのバイト列 (複合でない)
/// - 拒む: 複合、読めない並び、繰り返しや 8 ビットや曲線の印なら `None`
/// - 後: 境界の矩形と輪郭ごとの点の並び
fn simple_glyph(bytes: &[u8]) -> Option<Glyph> {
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
    let points = ends.last().map_or(0, |e| e.checked_add(1).unwrap_or(0));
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
    at = read;
    // x の差の列。
    let mut xs = Vec::new();
    let mut x = 0i16;
    for i in 0..points {
        let flag = flags.get(i).copied()?;
        let short = flag & 2 != 0;
        let same = flag & 0x10 != 0;
        let delta = if short {
            let v = i16::from(*bytes.get(at)?);
            at = at.checked_add(1)?;
            if same { v } else { v.checked_neg()? }
        } else if same {
            0
        } else {
            let v = r.i16(at)?;
            at = at.checked_add(2)?;
            v
        };
        x = x.wrapping_add(delta);
        xs.push(x);
    }
    // y の差の列。
    let mut ys = Vec::new();
    let mut y = 0i16;
    for i in 0..points {
        let flag = flags.get(i).copied()?;
        let short = flag & 4 != 0;
        let same = flag & 0x20 != 0;
        let delta = if short {
            let v = i16::from(*bytes.get(at)?);
            at = at.checked_add(1)?;
            if same { v } else { v.checked_neg()? }
        } else if same {
            0
        } else {
            let v = r.i16(at)?;
            at = at.checked_add(2)?;
            v
        };
        y = y.wrapping_add(delta);
        ys.push(y);
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    for end in &ends {
        let mut contour = Vec::new();
        for i in start..=(*end) {
            let (Some(&px), Some(&py)) = (xs.get(i), ys.get(i)) else {
                return None;
            };
            let on = flags.get(i).copied().unwrap_or(0) & 1 != 0;
            if on {
                contour.push((px, py));
            }
        }
        out.push(contour);
        start = end.checked_add(1)?;
    }
    Some((bbox, out))
}

/// hmtx は numberOfHMetrics までは幅と左余白の組、以降は左余白だけを持つ。
///
/// # 契約
/// - 前: hhea と hmtx は同じフォントの表
/// - 拒む: 幅の数又は使う幅を読めなければ `None`
/// - 後: グリフごとの送り幅。幅の末尾を繰り返す。幅が一つもなければ 0
fn horizontal_advances(hhea: &Reader<'_>, hmtx: Reader<'_>, count: u16) -> Option<Vec<u16>> {
    let metrics = hhea.u16(34)?.min(count);
    let mut widths = Vec::with_capacity(usize::from(count));
    for g in 0..metrics {
        widths.push(hmtx.u16(usize::from(g).checked_mul(4)?)?);
    }
    let last = widths.last().copied().unwrap_or(0);
    widths.resize(usize::from(count), last);
    Some(widths)
}

/// # 契約
/// - 前: loca はグリフの位置の表
/// - 拒む: 表から位置を読めなければ `None`
/// - 後: 長形式はバイト単位、短形式は 2 バイト単位で格納された位置をバイト単位にそろえる
fn glyph_offset(loca: &Reader<'_>, index: usize, long: bool) -> Option<usize> {
    if long {
        usize::try_from(loca.u32(index.checked_mul(4)?)?).ok()
    } else {
        usize::from(loca.u16(index.checked_mul(2)?)?).checked_mul(2)
    }
}

/// # 契約
/// - 前: long は head の indexToLocFormat が 1 か
/// - 拒む: 位置、範囲又は輪郭が読めなければ `None`
/// - 後: 番号順のグリフ。表がない場合と長さ 0 のグリフは輪郭なし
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
pub fn parse(bytes: &[u8]) -> Option<Ttf> {
    parse_face(bytes, 0)
}

/// フォントのバイト列の面のファミリ名の並び (TTC の面の選択に使う)。
///
/// 篩型で絞らない: バイト列は任意のファイルの並び
///
/// # 契約
/// - 拒む: 見出しか名前表を読めなければ `None`
/// - 後: 面ごとのファミリ名 (全ての言語) の並び @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
#[flux_rs::sig(fn(&[u8]) -> Option<Vec<Vec<Vec<u16>>>>)]
pub fn face_families(bytes: &[u8]) -> Option<Vec<Vec<Vec<u16>>>> {
    let mut out = Vec::new();
    for offset in face_offsets(bytes)? {
        let list = tables_at(bytes, offset)?;
        let names = match list.get(*b"name") {
            Some(name) => family_names(name)?.into_iter().map(|(_, units)| units).collect(),
            None => Vec::new(),
        };
        out.push(names);
    }
    Some(out)
}

/// フォントのバイト列の `face` 番目の面を読む。
///
/// 篩型で絞らない: バイト列は任意のファイルの並び
///
/// # 契約
/// - 拒む: TrueType でない、面が無い、読めない表、複合のグリフがあれば `None`
/// - 後: 読んだフォント @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
#[flux_rs::sig(fn(&[u8], usize) -> Option<Ttf>)]
pub fn parse_face(bytes: &[u8], face: usize) -> Option<Ttf> {
    let offset = *face_offsets(bytes)?.get(face)?;
    let list = tables_at(bytes, offset)?;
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
        Some(os2) => Some(Os2 { avg: os2.i16(2)?, win_ascent: os2.u16(74)?, win_descent: os2.u16(76)?, cp932: os2.u32(78).unwrap_or(0) & 0x0002_0000 != 0 }),
        None => None,
    };
    let fixed_pitch = match list.get(*b"post") {
        Some(post) => post.u32(12)? != 0,
        None => false,
    };
    let glyphs = outlines(&list, num_glyphs, long_loca)?;
    let named = match list.get(*b"name") {
        Some(name) => family_names(name)?,
        None => Vec::new(),
    };
    let family = named.iter().find(|(language, _)| *language == 0x409).map_or_else(Vec::new, |(_, units)| units.clone());
    let families = named.into_iter().map(|(_, units)| units).collect();
    let cmap = match list.get(*b"cmap") {
        Some(cmap) => character_map(cmap)?,
        None => Vec::new(),
    };
    let bitmaps = match (list.get(*b"EBLC"), list.get(*b"EBDT")) {
        (Some(eblc), Some(ebdt)) => super::ebdt::parse(eblc.bytes, ebdt.bytes),
        _ => None,
    };
    Some(Ttf { upm, head_box, hhea, num_glyphs, os2, fixed_pitch, advances, glyphs, cmap, family, families, bitmaps })
}

/// 篩型で絞らない: 名前表は任意のバイト列
///
/// # 契約
/// - 前: name は名前表
/// - 拒む: レコードまたは名前を読み取れなければ `None`
/// - 後: (3, 1, 言語, 1) に一致するファミリ名を (言語, 名前) で言語ごとに集めた並び (同じ言語は最後のもの)。無ければ空
#[flux_rs::sig(fn(Reader) -> Option<Vec<(u16, Vec<u16>)>>)]
fn family_names(name: Reader<'_>) -> Option<Vec<(u16, Vec<u16>)>> {
    let mut by_language: Vec<(u16, Vec<u16>)> = Vec::new();
    let count = usize::from(name.u16(2)?);
    let storage = usize::from(name.u16(4)?);
    for i in 0..count {
        let at = 6usize.checked_add(i.checked_mul(12)?)?;
        let platform = name.u16(at)?;
        let encoding = name.u16(at.checked_add(2)?)?;
        let language = name.u16(at.checked_add(4)?)?;
        let id = name.u16(at.checked_add(6)?)?;
        if (platform, encoding, id) == (3, 1, 1) {
            let length = usize::from(name.u16(at.checked_add(8)?)?);
            let offset = usize::from(name.u16(at.checked_add(10)?)?);
            let base = storage.checked_add(offset)?;
            let mut units = Vec::new();
            for k in 0..length.checked_div(2)? {
                units.push(name.u16(base.checked_add(k.checked_mul(2)?)?)?);
            }
            match by_language.iter_mut().find(|(lang, _)| *lang == language) {
                Some((_, kept)) => *kept = units,
                None => by_language.push((language, units)),
            }
        }
    }
    Some(by_language)
}

/// # 契約
/// - 前: cmap は文字対応表
/// - 拒む: 見出しまたは副表の位置を読み取れなければ `None`
/// - 後: (3, 10)・(3, 1)・(3, 0) の優先順で読めた最初の形式 4 の表。無ければ空
fn character_map(cmap: Reader<'_>) -> Option<Vec<(u32, u16)>> {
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
            return Some(parsed);
        }
    }
    Some(Vec::new())
}

/// 符号位置のグリフの番号 (無ければ 0)。
///
/// # 契約
/// - 後: cmap にあればその番号、無ければ 0 @test(sake::guests gdifont::the_default_host_matches_windows)
pub fn glyph_of(font: &Ttf, cp: u32) -> u16 {
    font.cmap.iter().find(|(c, _)| *c == cp).map_or(0, |(_, g)| *g)
}
