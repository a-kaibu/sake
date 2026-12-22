//! PNG。
//!
//! 検査の数 (CRC) は見ない。画素の流れは、決まった大きさの置き場所へ少しずつ解き、丸ごとある行から絵に移す。流れが壊れていれば、
//! 誤りの見つかったときに置き場所にあった行は残らない。

#[cfg(test)]
mod tests;

use super::inflate::{End, Flow, inflate};
use super::{Fault, Picture, Reads, Rows, Unread};
use crate::{Depth, Format, Palette, Size};

/// 名乗り。
pub(super) const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// 読む絵の一辺の上限。
const LARGEST: u32 = 512_000;
/// 画素の流れを一度に読むバイト数。塊の長さと名前もこの中に数える。
const PORTION: usize = 5120;
/// 塊の長さと名前のバイト数。
const NAMED: usize = 8;
/// 解いた流れの置き場所の、一行より大きい分。
const SPARE: usize = 258;
/// 組み込んだ順の絵の、6 段目までを一度に解くバイト数の下限。
const BLOCK: usize = 2048;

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
    /// パレットの塊の、ファイルの中の始まり。塊が無ければ 0。
    colors: usize,
    /// 画素より前の透明色。
    clear: Option<&'a [u8]>,
    /// 画素より前の解像度。
    density: Option<[u8; 9]>,
    /// 画素の流れ。
    pixels: Vec<u8>,
    /// 流れを渡す切れ目 (それまでのバイト数)。
    seams: Vec<usize>,
    /// 初めの画素の塊の、ファイルの中の始まり。
    start: usize,
    /// 初めの画素の塊の終わり (次の塊の長さと名前も)。途中で終わる塊なら `None`。
    end: Option<usize>,
}

impl<'a> Chunks<'a> {
    /// 塊を終わりの塊かファイルの終わりまで読む。
    ///
    /// # 契約
    /// - 拒む: 絵の見出しか画素が無ければ `Header` @test(pictures_match_the_measured_files)
    /// - 後: 見出しとパレットは初め、透明色と解像度は終わりの塊。途中で終わる塊は、初めの画素の塊だけがあるだけ残る @test(pictures_match_the_measured_files)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&[u8]) -> Result<Self, Fault>)]
    fn read(data: &'a [u8]) -> Result<Chunks<'a>, Fault> {
        let mut found = Chunks::default();
        let mut started = false;
        let mut rest = data.get(SIGNATURE.len()..).unwrap_or(&[]);
        while let Some((&[l0, l1, l2, l3, n0, n1, n2, n3], after)) = rest.split_first_chunk::<8>() {
            let name = [n0, n1, n2, n3];
            let start = data.len().saturating_sub(rest.len());
            let length = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])).map_err(|_| Fault::Header)?;
            // 塊の後の 4 バイトの検査の数まであって、塊が全て揃う。
            let Some(body) = after.get(..length).filter(|_| after.len().saturating_sub(length) >= 4) else {
                if &name == b"IDAT" && found.pixels.is_empty() {
                    found.start = start;
                    found.portions(after.get(..length).unwrap_or(after));
                }
                break;
            };
            match &name {
                b"IHDR" => found.header = found.header.or_else(|| body.first_chunk().copied()),
                b"PLTE" if found.palette.is_none() => {
                    found.palette = Some(body);
                    found.colors = start;
                }
                b"tRNS" if !started => found.clear = Some(body),
                b"pHYs" if !started => found.density = body.try_into().ok().or(found.density),
                b"IDAT" => {
                    if !started {
                        found.start = start;
                        found.end = Some(start.saturating_add(length).saturating_add(NAMED.wrapping_mul(2).wrapping_add(4)));
                    }
                    started = true;
                    found.portions(body);
                }
                b"IEND" => break,
                _ => {}
            }
            rest = after.get(length.saturating_add(4)..).unwrap_or(&[]);
        }
        if found.header.is_none() || found.pixels.is_empty() { Err(Fault::Header) } else { Ok(found) }
    }

    /// 絵を作り終えたときの、流れの位置。
    ///
    /// # 契約
    /// - 後: 索引の絵 (`colored`) は、終わりに初めのパレットの塊を読み直すので、その検査の数の後 (塊が無ければ 12)。ほかは初めの画素の塊の名前の後 @test(files_tell_where_they_are_read)
    ///
    /// 篩型で絞らない: 塊はどこにあっても
    #[flux_rs::spec(fn(&Self, bool) -> usize)]
    fn rest(&self, colored: bool) -> usize {
        if colored {
            self.colors.saturating_add(NAMED).saturating_add(self.palette.map_or(0, <[u8]>::len)).saturating_add(4)
        } else {
            self.start.saturating_add(NAMED)
        }
    }

    /// 画素を写すときに読む所。
    ///
    /// # 契約
    /// - 後: 画素の塊が一つで、次の塊の名前までを一度に読めれば、その終わり。ほかは終わりを答えない @test(files_tell_where_they_are_read)
    ///
    /// 篩型で絞らない: 塊はどれでも
    #[flux_rs::spec(fn(&Self) -> Reads)]
    fn reads(&self) -> Reads {
        let end = self.end.filter(|end| self.seams.len() == 1 && end.saturating_sub(self.start) <= PORTION);
        Reads::Ahead { end: end.and_then(|end| u64::try_from(end).ok()) }
    }

    /// 画素の塊の中身を足す。
    ///
    /// # 契約
    /// - 後: 流れの後に `body` と、塊の頭から [`PORTION`] バイトごとの切れ目と終わりの切れ目 @test(errors_past_a_row_lose_it_within_a_portion)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    fn portions(&mut self, body: &[u8]) {
        let (first, rest) = body.split_at_checked(PORTION.saturating_sub(NAMED)).unwrap_or((body, &[]));
        for part in std::iter::once(first).chain(rest.chunks(PORTION)) {
            self.pixels.extend_from_slice(part);
            self.seams.push(self.pixels.len());
        }
    }
}

/// PNG を読む。
///
/// # 契約
/// - 拒む: 塊は [`Chunks::read`]、色の種類・深さ・並べ方・パレットの違いは `Header`、辺が 0 なら `Empty`、[`LARGEST`] を超えれば `Pixels` @test(pictures_match_the_measured_files)
/// - 後: 画素が壊れていても、残った行のある絵と、初めの画素の塊の名前の後の位置 @test(pictures_match_the_measured_files) @test(files_tell_where_they_are_read)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8]) -> Result<(Picture, u64), Unread>)]
pub(super) fn read(data: &[u8]) -> Result<(Picture, u64), Unread> {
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
    let rest = u64::try_from(found.rest(palette.is_some())).map_err(|_| Fault::Header)?;
    Ok((Picture { size, format: layout.format, resolution: resolution(found.density), palette, pixels: Ok(rows), reads: found.reads() }, rest))
}

/// 解像度の塊の、1 インチの画素の数。
///
/// # 契約
/// - 後: 単位がメートルなら 0.0254 を掛けて単精度に丸めた数、塊が無いか単位が違えば 96 @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: 塊はどのバイト列でも
#[flux_rs::spec(fn(Option<[u8; 9]>) -> [f64; 2])]
fn resolution(density: Option<[u8; 9]>) -> [f64; 2] {
    match density {
        Some([x0, x1, x2, x3, y0, y1, y2, y3, 1]) => {
            [[x0, x1, x2, x3], [y0, y1, y2, y3]].map(|meter| single(f64::from(u32::from_be_bytes(meter)) * 0.0254))
        }
        Some(_) | None => [96.0; 2],
    }
}

/// 最も近い単精度の数。
///
/// # 契約
/// - 後: 2 の 29 乗より 1 大きい数を掛けて引き戻すと、53 ビットの下の 29 ビットが丸めて落ちる @test(meters_are_rounded_to_single_precision)
///
/// 篩型で絞らない: 解像度は 2 の 32 乗より小さい
#[flux_rs::spec(fn(f64) -> f64)]
pub(super) const fn single(value: f64) -> f64 {
    let scaled = value * 536_870_913.0;
    scaled - (scaled - value)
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

/// 透明色の塊の色。
///
/// # 契約
/// - 拒む: 透明色を持たない種類の色と、長さの合わない塊は `None` @test(pictures_match_the_measured_files)
/// - 後: 標本ごとの 16 ビット。16 ビットより浅い灰色は 1 バイトの塊も 2 バイトを超える塊も受け、8 ビットの三色は下のバイトだけを見る @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: 塊はどのバイト列でも (拒む)
#[flux_rs::spec(fn(Color, u8, &[u8]) -> Option<[u16; 3]>)]
fn key(color: Color, depth: u8, clear: &[u8]) -> Option<[u16; 3]> {
    match color {
        Color::Gray => {
            let high = *clear.first()?;
            let fits = if depth == 16 { clear.len() == 2 } else { true };
            fits.then(|| [u16::from_be_bytes([high, clear.get(1).copied().unwrap_or(0)]); 3])
        }
        Color::Rgb => {
            let [r1, r0, g1, g0, b1, b0] = <[u8; 6]>::try_from(clear).ok()?;
            let high = |byte: u8| if depth == 8 { 0 } else { byte };
            Some([[high(r1), r0], [high(g1), g0], [high(b1), b0]].map(u16::from_be_bytes))
        }
        Color::Index | Color::GrayAlpha | Color::Rgba => None,
    }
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
        let key = clear.and_then(|clear| key(color, depth, clear));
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

/// 解いた流れから行を移し終えた所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Taken {
    /// 絵の行が全て揃った。
    All,
    /// 流れは決まりどおりに終わったが、絵には足りない。
    Short,
    /// 途中でデータが無くなった。
    Cut,
    /// 誤りの前に、ここまでの行を移した。
    Bad(usize),
}

/// 一度に移すバイト数と、その回数の並び。一行 (頭の 1 バイトも) か、[`Pass`] の段の続き。
type Runs = Vec<(usize, usize)>;

/// `at` までに移せる所と、その次に移すバイト数。
///
/// # 契約
/// - 後: `at` 以下で最も後の区切り。並びの終わりなら、次は 0 @test(errors_past_a_row_lose_it_within_a_portion)
///
/// 篩型で絞らない: 並びはどの値でも
#[flux_rs::spec(fn(&Runs, usize) -> (usize, usize))]
fn moved(runs: &Runs, at: usize) -> (usize, usize) {
    let mut start = 0_usize;
    for &(line, count) in runs {
        let end = start.saturating_add(line.saturating_mul(count));
        if at < end {
            let inside = at.saturating_sub(start);
            return (at.saturating_sub(inside.checked_rem(line).unwrap_or(0)), line);
        }
        start = end;
    }
    (start, 0)
}

/// 流れを解いて、行をどこまで移せるかを決める。
///
/// 次に移すバイト数より [`SPARE`] だけ多く解く。それだけ解けるか、読んだデータが尽きるごとに、揃った分を移す。
///
/// # 契約
/// - 後: 誤りがあれば、それを見つけた回より前に移した行だけ。絵が揃った後の誤りは見つけない @test(errors_past_a_row_lose_it_within_a_portion)
///
/// 篩型で絞らない: 並びはどの値でも
#[flux_rs::spec(fn(&Chunks, &Runs) -> (Vec<u8>, Taken))]
fn unpacked(found: &Chunks<'_>, runs: &Runs) -> (Vec<u8>, Taken) {
    let (whole, _) = moved(runs, usize::MAX);
    let room = runs.iter().map(|&(line, _)| line).max().unwrap_or(0).saturating_add(SPARE);
    let Flow { data, seams, end } = inflate(&found.pixels, &found.seams, whole.saturating_add(room).saturating_add(1));
    let taken = match end {
        End::Whole | End::Cut | End::More if data.len() >= whole => Taken::All,
        End::Whole | End::More => Taken::Short,
        End::Cut => Taken::Cut,
        End::Bad(_) => {
            let (mut taken, mut next) = moved(runs, 0);
            for (&held, last) in seams.iter().map(|held| (held, false)).chain(std::iter::once((&data.len(), true))) {
                while next > 0 && held > taken.saturating_add(next).saturating_add(SPARE) {
                    (taken, next) = moved(runs, taken.saturating_add(next).saturating_add(SPARE));
                }
                if !last && held > taken {
                    (taken, next) = moved(runs, held);
                }
            }
            if taken >= whole { Taken::All } else { Taken::Bad(taken) }
        }
    };
    (data, taken)
}

/// 上の行から順に並ぶ画素の行。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 流れが決まりどおりに終われば、途中までの行の残りは 0。ほかは、丸ごと移した行だけ @test(errors_past_a_row_lose_it_within_a_portion) @test(pictures_match_the_measured_files)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&Chunks, Size, u32) -> Result<Rows, Fault>)]
fn straight(found: &Chunks<'_>, size: Size, bits: u32) -> Result<Rows, Fault> {
    let len = row_len(size.width, bits)?;
    let line = len.saturating_add(1);
    let height = usize::try_from(size.height).map_err(|_| Fault::Pixels)?;
    let (mut data, taken) = unpacked(found, &vec![(line, height)]);
    match taken {
        Taken::All => data.truncate(line.saturating_mul(height)),
        Taken::Short => data.resize(data.len().next_multiple_of(line), 0),
        Taken::Cut => {}
        Taken::Bad(held) => data.truncate(held),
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

/// 組み込んだ順 (Adam7) の一段。
#[derive(Clone, Copy, Debug)]
struct Pass {
    /// 流れの中の始まり。
    start: usize,
    /// 一行のバイト数 (頭の 1 バイトも)。
    line: usize,
    width: u32,
    height: usize,
    /// 左上の画素と、横と縦の間隔。
    grid: (u32, u32, u32, u32),
}

impl Pass {
    /// 絵の 0 行目に使うか。
    ///
    /// # 契約
    /// - 後: 上の端から始まって、行のある段なら真 @test(woven_pictures_keep_whole_passes)
    ///
    /// 篩型で絞らない: 段はどれでも
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn first(&self) -> bool {
        let (_, top, _, _) = self.grid;
        top == 0 && self.height > 0
    }

    /// 流れの中の終わり。
    ///
    /// # 契約
    /// - 後: 始まりに、行の数だけ一行のバイト数を足した所 @test(woven_pictures_keep_whole_passes)
    ///
    /// 篩型で絞らない: 段はどれでも
    #[flux_rs::spec(fn(&Self) -> usize)]
    const fn end(&self) -> usize {
        self.start.saturating_add(self.height.saturating_mul(self.line))
    }

    /// 段の行 `lines` を絵に置く。
    ///
    /// # 契約
    /// - 拒む: 番地の幅に収まらなければ `Pixels`
    /// - 後: 段の画素だけが変わる @test(woven_pictures_keep_whole_passes)
    /// - 変える: rows
    /// - 失敗: 変えうる rows — そこまでの画素を置いた後で止まる
    ///
    /// 篩型で絞らない: 行はどのバイト列でも
    #[flux_rs::spec(fn(&Self, &[Vec<u8>], &mut Rows, u32) -> Result<(), Fault>)]
    fn lay(&self, lines: &[Vec<u8>], rows: &mut Rows, bits: u32) -> Result<(), Fault> {
        let (left, top, across, down) = self.grid;
        let across = usize::try_from(across).map_err(|_| Fault::Pixels)?;
        let down = usize::try_from(down).map_err(|_| Fault::Pixels)?;
        for (y, line) in (top..).step_by(down).zip(lines) {
            let mut row = rows.take(y);
            for (at, x) in (0..self.width).zip((left..).step_by(across)) {
                place(&mut row, x, line, at, bits)?;
            }
            rows.put(y, row);
        }
        Ok(())
    }
}

/// 大きさから、段の並びを決める。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 7 つの段。幅か高さの無い段は 0 行 @test(woven_pictures_keep_whole_passes)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(Size, u32) -> Result<Vec<Pass>, Fault>)]
fn passes(size: Size, bits: u32) -> Result<Vec<Pass>, Fault> {
    let mut passes = Vec::new();
    let mut start = 0_usize;
    for grid in ADAM7 {
        let (left, top, across, down) = grid;
        let width = size.width.saturating_sub(left).div_ceil(across);
        let height = if width == 0 { 0 } else { size.height.saturating_sub(top).div_ceil(down) };
        let height = usize::try_from(height).map_err(|_| Fault::Pixels)?;
        let line = row_len(width, bits)?.saturating_add(1);
        passes.push(Pass { start, line, width, height, grid });
        start = start.saturating_add(height.saturating_mul(line));
    }
    Ok(passes)
}

/// 6 段目までを解く、一回ごとのバイト数。`end` は 6 段目の終わり。
///
/// Windows は絵の 0 行目を作りながら、使う段の初めの行が揃うまで [`BLOCK`] バイト以上ずつ解く。1 行目は 7 段目から来るので、残りを
/// 一度に解く。
///
/// # 契約
/// - 後: 足すと `end` になる @test(woven_pictures_keep_whole_passes)
///
/// 篩型で絞らない: 段の並びはどの値でも
#[flux_rs::spec(fn(&[Pass], usize) -> Runs)]
fn turns(passes: &[Pass], end: usize) -> Runs {
    let mut turns = Vec::new();
    let mut held = 0_usize;
    for pass in passes.iter().filter(|pass| pass.first() && pass.start < end) {
        let missing = pass.start.saturating_add(pass.line).saturating_sub(held);
        if missing > 0 {
            let turn = missing.max(BLOCK).min(end.saturating_sub(held));
            held = held.saturating_add(turn);
            turns.push((turn, 1));
        }
    }
    turns.push((end.saturating_sub(held), 1));
    turns
}

/// 組み込んだ順 (Adam7) に並ぶ画素の行。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 6 段目までは [`turns`] の回ごとに揃った分だけ残り、終わりの揃わない行はフィルタを戻さない。0 行目を作る回の途中で流れが決まりどおりに終わっていれば、足りなかった段の初めの行も、フィルタを戻さずにあるだけ残る。7 段目は [`straight`] と同じ行が残る @test(woven_pictures_keep_whole_passes)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&Chunks, Size, u32) -> Result<Rows, Fault>)]
fn woven(found: &Chunks<'_>, size: Size, bits: u32) -> Result<Rows, Fault> {
    let len = row_len(size.width, bits)?;
    let mut rows = Rows::new(vec![0; len]);
    let passes = passes(size, bits)?;
    let seventh = passes.last().copied().ok_or(Fault::Pixels)?;
    let mut runs = turns(&passes, seventh.start);
    runs.push((seventh.line, seventh.height));
    let (mut data, taken) = unpacked(found, &runs);
    let held = if let Taken::Bad(held) = taken { held } else { data.len() };
    let (moved, _) = moved(&runs, held);
    let short = taken == Taken::Short && held < seventh.start;
    let written = if taken == Taken::Short && !short {
        // 7 段目の途中までの行の残りは 0。
        let part = held.saturating_sub(seventh.start).next_multiple_of(seventh.line);
        data.resize(seventh.start.saturating_add(part), 0);
        data.len()
    } else {
        moved
    };
    let late = if short { passes.iter().position(|pass| pass.first() && pass.start.saturating_add(pass.line) > written) } else { None };
    for (at, pass) in passes.iter().enumerate() {
        let kept = data.get(pass.start..pass.end().min(written)).unwrap_or(&[]);
        let step = step(bits)?;
        let len = pass.line.saturating_sub(1);
        let mut lines = unfiltered(kept, len, step);
        // 揃わなかった行。
        let part = if late == Some(at) {
            data.get(pass.start..held.min(pass.start.saturating_add(pass.line))).unwrap_or(&[])
        } else {
            kept.chunks_exact(pass.line).remainder()
        };
        if let Some((_, part)) = part.split_first() {
            let mut part = part.to_vec();
            part.resize(len, 0);
            lines.push(part);
        }
        pass.lay(&lines, &mut rows, bits)?;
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
#[flux_rs::spec(fn(&mut [u8], u32, &[u8], u32, u32) -> Result<(), Fault>)]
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
