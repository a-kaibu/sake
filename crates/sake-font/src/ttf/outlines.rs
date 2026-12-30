//! 輪郭 (glyf) の読み方。

use super::*;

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
pub(super) fn outlines(list: &Tables<'_>, count: u16, long: bool) -> Option<Vec<Option<Glyph>>> {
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
