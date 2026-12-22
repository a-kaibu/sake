//! PNG。
//!
//! 検査の数 (CRC) は見ない。画素の流れが壊れていれば、壊れた所より前の行だけが残る。組み込んだ順の絵 (Adam7) は、流れが壊れていれば何も
//! 残らない。

use super::inflate::{End, inflate};
use super::{Fault, Picture, Rows, Unread};
use crate::{Depth, Format, Palette, Size};

/// 名乗り。
pub(super) const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// 読む絵の一辺の上限。
const LARGEST: u32 = 1_000_000;
/// 画素の流れを一度に渡すバイト数の上限。
const PORTION: usize = 8192;

/// Adam7 の、段ごとの左上の画素と、横と縦の間隔。
pub(super) const ADAM7: [(u32, u32, u32, u32); 7] = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];

/// 画素の種類 (見出しの色の種類)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Color {
    Gray,
    Rgb,
    Index,
    GrayAlpha,
    Rgba,
}

impl Color {
    /// 1 画素の標本の数。
    ///
    /// # 契約
    /// - 後: 1 から 4 @test(pictures_match_the_measured_files)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn samples(self) -> u32 {
        match self {
            Color::Gray | Color::Index => 1,
            Color::GrayAlpha => 2,
            Color::Rgb => 3,
            Color::Rgba => 4,
        }
    }
}

/// 塊から拾った中身。
#[derive(Clone, Debug, Default)]
struct Chunks<'a> {
    header: Option<[u8; 13]>,
    palette: Option<&'a [u8]>,
    /// 画素より前の透明色。
    clear: Option<&'a [u8]>,
    /// 画素より前の解像度。
    density: Option<[u8; 9]>,
    /// 画素の流れ。
    pixels: Vec<u8>,
    /// 流れを渡す切れ目 (それまでのバイト数)。
    seams: Vec<usize>,
}

impl<'a> Chunks<'a> {
    /// 塊を終わりの塊かファイルの終わりまで読む。
    ///
    /// # 契約
    /// - 拒む: 絵の見出しか画素が無ければ `Header`、透明色が二つあれば `Unmeasured` @test(pictures_match_the_measured_files)
    /// - 後: 見出しとパレットは初め、解像度は終わりの塊。途中で終わる塊は、初めの画素の塊だけがあるだけ残る @test(pictures_match_the_measured_files)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&[u8]) -> Result<Self, Unread>)]
    fn read(data: &'a [u8]) -> Result<Chunks<'a>, Unread> {
        let mut found = Chunks::default();
        let mut started = false;
        let mut rest = data.get(SIGNATURE.len()..).unwrap_or(&[]);
        while let Some((&[l0, l1, l2, l3, n0, n1, n2, n3], after)) = rest.split_first_chunk::<8>() {
            let name = [n0, n1, n2, n3];
            let length = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])).map_err(|_| Fault::Header)?;
            // 塊の後の 4 バイトの検査の数まであって、塊が全て揃う。
            let Some(body) = after.get(..length).filter(|_| after.len().saturating_sub(length) >= 4) else {
                if &name == b"IDAT" && found.pixels.is_empty() {
                    found.portions(after.get(..length).unwrap_or(after));
                }
                break;
            };
            match &name {
                b"IHDR" => found.header = found.header.or_else(|| body.first_chunk().copied()),
                b"PLTE" => found.palette = found.palette.or(Some(body)),
                b"tRNS" if !started => {
                    if found.clear.replace(body).is_some() {
                        return Err(Unread::Unmeasured);
                    }
                }
                b"pHYs" if !started => found.density = body.try_into().ok().or(found.density),
                b"IDAT" => {
                    started = true;
                    found.portions(body);
                }
                b"IEND" => break,
                _ => {}
            }
            rest = after.get(length.saturating_add(4)..).unwrap_or(&[]);
        }
        if found.header.is_none() || found.pixels.is_empty() { Err(Fault::Header.into()) } else { Ok(found) }
    }

    /// 画素の塊の中身を足す。
    ///
    /// # 契約
    /// - 後: 流れの後に `body` と、[`PORTION`] バイトごとと終わりの切れ目 @test(errors_past_a_row_lose_it_within_a_portion)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    fn portions(&mut self, body: &[u8]) {
        for part in body.chunks(PORTION) {
            self.pixels.extend_from_slice(part);
            self.seams.push(self.pixels.len());
        }
    }
}

/// PNG を読む。
///
/// # 契約
/// - 拒む: 塊は [`Chunks::read`]、色の種類・深さ・並べ方・パレットの違いは `Header`、辺が 0 なら `Empty`、[`LARGEST`] を超えれば `Pixels` @test(pictures_match_the_measured_files)
/// - 後: 画素が壊れていても、残った行のある絵 @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8]) -> Result<Picture, Unread>)]
pub(super) fn read(data: &[u8]) -> Result<Picture, Unread> {
    let found = Chunks::read(data)?;
    let Some([w0, w1, w2, w3, h0, h1, h2, h3, depth, kind, _, _, laced]) = found.header else { return Err(Fault::Header.into()) };
    let size = Size { width: u32::from_be_bytes([w0, w1, w2, w3]), height: u32::from_be_bytes([h0, h1, h2, h3]) };
    let color = match (kind, depth) {
        (0, 1 | 2 | 4 | 8 | 16) => Color::Gray,
        (2, 8 | 16) => Color::Rgb,
        (3, 1 | 2 | 4 | 8) => Color::Index,
        (4, 8 | 16) => Color::GrayAlpha,
        (6, 8 | 16) => Color::Rgba,
        _ => return Err(Fault::Header.into()),
    };
    if laced > 1 {
        return Err(Fault::Header.into());
    }
    if size.width == 0 || size.height == 0 {
        return Err(Fault::Empty.into());
    }
    if size.width > LARGEST || size.height > LARGEST {
        return Err(Fault::Pixels.into());
    }
    let layout = Layout::new(color, depth, found.clear)?;
    let palette = match color {
        Color::Index => Some(indexed(found.palette, found.clear.unwrap_or(&[])).ok_or(Fault::Header)?),
        Color::Gray => layout.gray_palette(),
        Color::Rgb | Color::GrayAlpha | Color::Rgba => None,
    };
    let bits = u32::from(depth).wrapping_mul(color.samples());
    let raw = if laced == 1 { woven(&found, size, bits) } else { straight(&found, size, bits) }?;
    let mut rows = Rows::new(layout.row(&raw.blank));
    for (y, row) in raw.held {
        rows.put(y, layout.row(&row));
    }
    Ok(Picture { size, format: layout.format, resolution: resolution(found.density), palette, pixels: Ok(rows) })
}

/// 解像度の塊の、1 インチの画素の数。
///
/// # 契約
/// - 後: 単位がメートルなら 0.0254 を掛けた数、塊が無いか単位が違えば 96 @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: 塊はどのバイト列でも
#[flux_rs::spec(fn(Option<[u8; 9]>) -> [f64; 2])]
fn resolution(density: Option<[u8; 9]>) -> [f64; 2] {
    match density {
        Some([x0, x1, x2, x3, y0, y1, y2, y3, 1]) => {
            [f64::from(u32::from_be_bytes([x0, x1, x2, x3])) * 0.0254, f64::from(u32::from_be_bytes([y0, y1, y2, y3])) * 0.0254]
        }
        Some(_) | None => [96.0; 2],
    }
}

/// パレットの塊と、番目ごとの透明度の塊のパレット。
///
/// # 契約
/// - 拒む: 色が 1 から 256 でなければ `None` @test(pictures_match_the_measured_files)
/// - 後: 3 バイトずつの色。透明度の塊より後の色は不透明 @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: 塊はどのバイト列でも (拒む)
#[flux_rs::spec(fn(Option<&[u8]>, &[u8]) -> Option<Palette>)]
fn indexed(palette: Option<&[u8]>, alphas: &[u8]) -> Option<Palette> {
    let mut colors = Vec::new();
    let mut alphas = alphas.iter().copied();
    for &[red, green, blue] in palette?.as_chunks::<3>().0 {
        colors.push(u32::from_le_bytes([blue, green, red, alphas.next().unwrap_or(255)]));
    }
    if colors.is_empty() { None } else { Palette::custom(colors) }
}

/// 一行の画素の並べ替え。
#[derive(Clone, Copy, Debug)]
struct Layout {
    format: Format,
    color: Color,
    wide: bool,
    /// 透明にする色 (標本ごとの 16 ビット)。
    key: Option<[u16; 3]>,
}

impl Layout {
    /// 色の種類・深さ・透明色の塊から決める。
    ///
    /// # 契約
    /// - 拒む: 深さが色の種類に無ければ `Header`
    /// - 後: 答える形式。透明色のある灰色は索引 (16 ビットなら Rgba64)、透明色のある三色は透明度つき。三色の透明色は 6 バイトだけを受ける @test(pictures_match_the_measured_files)
    ///
    /// 篩型で絞らない: 塊はどのバイト列でも
    #[flux_rs::spec(fn(Color, u8, Option<&[u8]>) -> Result<Self, Fault>)]
    fn new(color: Color, depth: u8, clear: Option<&[u8]>) -> Result<Layout, Fault> {
        let key = match (color, clear) {
            (Color::Gray, Some(clear)) => {
                let level = u16::from_be_bytes([clear.first().copied().unwrap_or(0), clear.get(1).copied().unwrap_or(0)]);
                Some([level; 3])
            }
            (Color::Rgb, Some(&[r0, r1, g0, g1, b0, b1])) => Some([[r0, r1], [g0, g1], [b0, b1]].map(u16::from_be_bytes)),
            (Color::Gray | Color::Rgb | Color::Index | Color::GrayAlpha | Color::Rgba, _) => None,
        };
        let format = match (color, depth, key) {
            (Color::Gray, 1, None) => Format::BlackWhite,
            (Color::Gray, 2, None) => Format::Gray2,
            (Color::Gray, 4, None) => Format::Gray4,
            (Color::Gray, 8, None) => Format::Gray8,
            (Color::Gray, 16, None) => Format::Gray16,
            (Color::Gray | Color::Index, 1, _) => Format::Index(Depth::One),
            (Color::Gray | Color::Index, 2, _) => Format::Index(Depth::Two),
            (Color::Gray | Color::Index, 4, _) => Format::Index(Depth::Four),
            (Color::Gray | Color::Index, 8, _) => Format::Index(Depth::Eight),
            (Color::Rgb, 8, None) => Format::Bgr24,
            (Color::Rgb, 16, None) => Format::Rgb48,
            (Color::Rgb, 8, Some(_)) | (Color::GrayAlpha | Color::Rgba, 8, _) => Format::Bgra32,
            (Color::Gray | Color::Rgb, 16, Some(_)) | (Color::GrayAlpha | Color::Rgba, 16, _) => Format::Rgba64,
            _ => return Err(Fault::Header),
        };
        Ok(Layout { format, color, wide: depth == 16, key })
    }

    /// 透明色のある 8 ビット以下の灰色のパレット。
    ///
    /// # 契約
    /// - 拒む: 索引の形式で答えなければ `None`
    /// - 後: 0 から白までの段。透明色の下のビットの段は透明な黒 @test(pictures_match_the_measured_files)
    ///
    /// 篩型で絞らない: 並べ方はどれでも
    #[flux_rs::spec(fn(&Self) -> Option<Palette>)]
    fn gray_palette(&self) -> Option<Palette> {
        let (Format::Index(depth), Some([key, _, _])) = (self.format, self.key) else { return None };
        let last = depth.mask();
        let [low, _] = key.to_le_bytes();
        let colors = (0..=last).map(|level| {
            let gray = u32::from(level).wrapping_mul(255).checked_div(u32::from(last)).unwrap_or(0);
            if level == low & last { 0 } else { 0xff00_0000 | gray.wrapping_mul(0x01_0101) }
        });
        Palette::custom(colors.collect())
    }

    /// ファイルの一行を、答える形式の一行にする。
    ///
    /// # 契約
    /// - 後: 1 バイトに収まる画素と灰色はそのまま、三色は青から (16 ビットは赤から、小さい桁を先に)、透明色の画素の透明度は 0 @test(pictures_match_the_measured_files)
    ///
    /// 篩型で絞らない: 行はどのバイト列でも
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<u8>)]
    fn row(&self, line: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(line.len());
        let seen = |pixel: [u16; 3]| if self.key == Some(pixel) { 0 } else { 0xff };
        match (self.color, self.wide) {
            (Color::Index | Color::Gray, false) => out.extend_from_slice(line),
            (Color::Rgb, false) => {
                for &[red, green, blue] in line.as_chunks::<3>().0 {
                    out.extend_from_slice(&[blue, green, red]);
                    if self.key.is_some() {
                        out.push(seen([red, green, blue].map(u16::from)));
                    }
                }
            }
            (Color::GrayAlpha, false) => {
                for &[gray, alpha] in line.as_chunks::<2>().0 {
                    out.extend_from_slice(&[gray, gray, gray, alpha]);
                }
            }
            (Color::Rgba, false) => {
                for &[red, green, blue, alpha] in line.as_chunks::<4>().0 {
                    out.extend_from_slice(&[blue, green, red, alpha]);
                }
            }
            (Color::Gray, true) => {
                for &[high, low] in line.as_chunks::<2>().0 {
                    if self.key.is_some() {
                        let alpha = seen([u16::from_be_bytes([high, low]); 3]);
                        out.extend_from_slice(&[low, high, low, high, low, high, alpha, alpha]);
                    } else {
                        out.extend_from_slice(&[low, high]);
                    }
                }
            }
            (Color::Rgb, true) => {
                for &[r1, r0, g1, g0, b1, b0] in line.as_chunks::<6>().0 {
                    out.extend_from_slice(&[r0, r1, g0, g1, b0, b1]);
                    if self.key.is_some() {
                        let alpha = seen([[r0, r1], [g0, g1], [b0, b1]].map(u16::from_le_bytes));
                        out.extend_from_slice(&[alpha, alpha]);
                    }
                }
            }
            (Color::GrayAlpha, true) => {
                for &[high, low, a1, a0] in line.as_chunks::<4>().0 {
                    out.extend_from_slice(&[low, high, low, high, low, high, a0, a1]);
                }
            }
            (Color::Rgba | Color::Index, true) => {
                for &[high, low] in line.as_chunks::<2>().0 {
                    out.extend_from_slice(&[low, high]);
                }
            }
        }
        out
    }
}

/// `width` 画素の一行のバイト数。
///
/// # 契約
/// - 拒む: 番地の幅に収まらなければ `Pixels`
/// - 後: ビット数の積を 8 で割って切り上げた数 @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: 幅はどの値でも (拒む)
#[flux_rs::spec(fn(u32, u32) -> Result<usize, Fault>)]
fn row_len(width: u32, bits: u32) -> Result<usize, Fault> {
    usize::try_from(u64::from(width).wrapping_mul(u64::from(bits)).div_ceil(8)).map_err(|_| Fault::Pixels)
}

/// 上の行から順に並ぶ画素の行。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 流れが終わりまで揃えば、途中までの行の残りは 0。揃わなければ、丸ごとある行だけで、出し切った後に同じ切れ目までの間で誤りの見つかる行も失う @test(errors_past_a_row_lose_it_within_a_portion) @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&Chunks, Size, u32) -> Result<Rows, Fault>)]
fn straight(found: &Chunks<'_>, size: Size, bits: u32) -> Result<Rows, Fault> {
    let len = row_len(size.width, bits)?;
    let line = len.saturating_add(1);
    let whole = usize::try_from(size.height).map_err(|_| Fault::Pixels)?.saturating_mul(line);
    let (mut data, end) = inflate(&found.pixels, whole);
    match end {
        End::Whole => {
            if !data.len().is_multiple_of(line) {
                data.resize(data.len().next_multiple_of(line), 0);
            }
        }
        End::More | End::Cut => {}
        End::Bad { written, found: broken } => {
            let part = |used: usize| found.seams.iter().position(|&seam| used <= seam);
            if part(written) == part(broken) && data.len().is_multiple_of(line) {
                data.truncate(data.len().saturating_sub(line));
            }
        }
    }
    let mut rows = Rows::new(vec![0; len]);
    let step = step(bits)?;
    for (y, row) in (0..).zip(unfiltered(&data, len, step)) {
        rows.put(y, row);
    }
    Ok(rows)
}

/// 左の画素までのバイト数。
///
/// # 契約
/// - 拒む: なし (番地の幅に収まる)
/// - 後: 1 画素のバイト数。1 バイトに満たなければ 1 @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: ビット数はどの値でも
#[flux_rs::spec(fn(u32) -> Result<usize, Fault>)]
fn step(bits: u32) -> Result<usize, Fault> {
    usize::try_from(bits.div_ceil(8)).map_err(|_| Fault::Pixels)
}

/// 丸ごとある行の、フィルタを戻した画素。
///
/// # 契約
/// - 後: 行の頭の種類 0 から 4 の決まりで戻した行。ほかの種類は 0 とみなす @test(filters_are_undone)
///
/// 篩型で絞らない: データはどのバイト列でも
#[flux_rs::spec(fn(&[u8], usize, usize) -> Vec<Vec<u8>>)]
fn unfiltered(data: &[u8], len: usize, step: usize) -> Vec<Vec<u8>> {
    let mut rows: Vec<Vec<u8>> = Vec::new();
    let mut above = vec![0; len];
    for line in data.chunks_exact(len.saturating_add(1)) {
        let Some((&kind, line)) = line.split_first() else { continue };
        let mut row: Vec<u8> = Vec::with_capacity(len);
        for (at, (&byte, &up)) in line.iter().zip(&above).enumerate() {
            let before = at.checked_sub(step);
            let left = before.and_then(|at| row.get(at)).copied().unwrap_or(0);
            let base = match kind {
                1 => left,
                2 => up,
                3 => left.midpoint(up),
                4 => nearest(left, up, before.and_then(|at| above.get(at)).copied().unwrap_or(0)),
                _ => 0,
            };
            row.push(byte.wrapping_add(base));
        }
        above.clone_from(&row);
        rows.push(row);
    }
    rows
}

/// 左・上・左上から見込んだ値に最も近いもの (Paeth のフィルタ)。
///
/// # 契約
/// - 後: 左 + 上 - 左上 に最も近い値。同じ近さなら左、上、左上の順 @kani(the_nearest_neighbor_is_chosen)
///
/// 篩型で絞らない: バイトはどの値でも
#[flux_rs::spec(fn(u8, u8, u8) -> u8)]
pub(super) const fn nearest(left: u8, up: u8, corner: u8) -> u8 {
    let (by_left, by_up) = (up.abs_diff(corner), left.abs_diff(corner));
    // 左上が二つの間にあるときだけ、左上の遠さは二つの差になる。ほかでは和で、選ばれない。
    let between = (left >= corner) != (up >= corner);
    let by_corner = if between { by_left.abs_diff(by_up) } else { u8::MAX };
    if by_left <= by_up && by_left <= by_corner {
        left
    } else if by_up <= by_corner {
        up
    } else {
        corner
    }
}

/// 組み込んだ順 (Adam7) に並ぶ画素の行。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 流れが終わりまで揃わなければ全て 0。揃っていて画素が足りなければ、1 段目は揃うときだけ、2 から 6 段目は 6 段目まで揃うときだけ、7 段目はあるだけ残る @test(woven_pictures_keep_whole_passes)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&Chunks, Size, u32) -> Result<Rows, Fault>)]
fn woven(found: &Chunks<'_>, size: Size, bits: u32) -> Result<Rows, Fault> {
    let mut rows = Rows::new(vec![0; row_len(size.width, bits)?]);
    // 段ごとの幅・高さと、終わりの位置。
    let mut passes = Vec::new();
    let mut end = 0_usize;
    for (left, top, across, down) in ADAM7 {
        let width = size.width.saturating_sub(left).div_ceil(across);
        let height = size.height.saturating_sub(top).div_ceil(down);
        let len = row_len(width, bits)?;
        if width > 0 {
            let height = usize::try_from(height).map_err(|_| Fault::Pixels)?;
            end = end.saturating_add(height.saturating_mul(len.saturating_add(1)));
        }
        passes.push((len, width, end));
    }
    let (data, stopped) = inflate(&found.pixels, end);
    match stopped {
        End::Whole | End::More => {}
        End::Cut | End::Bad { .. } => return Ok(rows),
    }
    let held = data.len();
    let sixth = passes.get(5).is_some_and(|&(_, _, end)| held >= end);
    let mut start = 0;
    for (at, (&(len, width, end), (left, top, across, down))) in passes.iter().zip(ADAM7).enumerate() {
        let kept = match at {
            0 => held >= end,
            6 => held > start,
            _ => sixth,
        };
        // 途中までの行の残りは 0。
        let mut part = data.get(start..end.min(held)).unwrap_or(&[]).to_vec();
        part.resize(part.len().next_multiple_of(len.saturating_add(1)), 0);
        start = end;
        if !kept || width == 0 {
            continue;
        }
        for (y, pass) in (top..).step_by(usize::try_from(down).map_err(|_| Fault::Pixels)?).zip(unfiltered(&part, len, step(bits)?)) {
            let row = rows.at(y);
            for (at, x) in (0..width).zip((left..).step_by(usize::try_from(across).map_err(|_| Fault::Pixels)?)) {
                place(row, x, &pass, at, bits)?;
            }
        }
    }
    Ok(rows)
}

/// 詰めた行 `from` の `at` 番目の画素を、行 `to` の `x` 番目に置く。
///
/// # 契約
/// - 拒む: 番地の幅に収まらなければ `Pixels`
/// - 後: `to` の `x` 番目は `from` の `at` 番目。ほかの画素は前のまま @kani(placed_pixels_leave_the_rest)
/// - 変える: to
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番目はどの値でも (行の外は何もしない)
#[flux_rs::spec(fn(&mut Vec<u8>, u32, &[u8], u32, u32) -> Result<(), Fault>)]
pub(super) fn place(to: &mut [u8], x: u32, from: &[u8], at: u32, bits: u32) -> Result<(), Fault> {
    let byte = |pixel: u32| usize::try_from(u64::from(pixel).wrapping_mul(u64::from(bits)) >> 3).map_err(|_| Fault::Pixels);
    let (target, source) = (byte(x)?, byte(at)?);
    if bits >= 8 {
        for (to, from) in to.iter_mut().skip(target).zip(from.iter().skip(source)).take(step(bits)?) {
            *to = *from;
        }
    } else if let (Some(to), Some(from)) = (to.get_mut(target), from.get(source)) {
        let shift = |pixel: u32| 8_u32.wrapping_sub(bits).wrapping_sub(pixel.wrapping_mul(bits) & 7);
        let mask = 0xff_u8.wrapping_shr(8_u32.wrapping_sub(bits));
        let value = from.wrapping_shr(shift(at)) & mask;
        *to = (*to & !mask.wrapping_shl(shift(x))) | value.wrapping_shl(shift(x));
    }
    Ok(())
}
