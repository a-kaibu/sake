//! BMP。
//!
//! 見出しは BITMAPCOREHEADER と、BITMAPINFOHEADER から始まる長いもの。圧縮した絵と、決まった並びでないビットの欄の絵は、
//! 意味の無い 4 バイト目が 0 の Bgr32 になる。

#[cfg(test)]
mod tests;

use super::{Fault, Picture, Reads, Rows, Unread, dword, word};
use crate::{Depth, Format, Palette, Size};

/// ファイルの見出しの長さ。
const FILE_HEADER: usize = 14;
/// 三つの色と透明度のビットの欄。
type Fields = [u32; 4];

/// 読んだ見出し。
#[derive(Clone, Copy, Debug)]
pub(super) struct Header {
    /// 見出しの長さ。
    len: usize,
    /// 画素の始まり。
    pixels: usize,
    /// 幅。
    width: i32,
    /// 高さ。負なら上の行から並ぶ。
    height: i32,
    bits: u16,
    /// 0 は詰めた画素、1 と 2 は連長圧縮、3 はビットの欄。
    compression: u32,
    /// 1 メートルの画素の数。
    density: [u32; 2],
    /// パレットの色の数。0 は全て。
    used: u32,
}

impl Header {
    /// 見出しを読む。
    ///
    /// # 契約
    /// - 拒む: 見出しの途中で終われば `Short`、見出しの長さが 12 でも 40 以上でもなければ `Unmeasured` @test(broken_bitmaps_answer_as_windows)
    /// - 後: 見出しの値 @test(bitmaps_match_the_measured_rules)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&[u8]) -> Result<Self, Unread>)]
    fn read(data: &[u8]) -> Result<Header, Unread> {
        let short = Unread::Fault(Fault::Short);
        let pixels = usize::try_from(dword(data, 10).ok_or(short)?).map_err(|_| short)?;
        let len = usize::try_from(dword(data, 14).ok_or(short)?).map_err(|_| short)?;
        if data.len().saturating_sub(FILE_HEADER) < len {
            return Err(short);
        }
        let half = |at: usize| word(data, at).ok_or(short);
        let whole = |at: usize| dword(data, at).ok_or(short);
        if len == 12 {
            return Ok(Header { len, pixels, width: i32::from(half(18)?), height: i32::from(half(20)?), bits: half(24)?, compression: 0, density: [0, 0], used: 0 });
        }
        if len < 40 {
            return Err(Unread::Unmeasured);
        }
        Ok(Header {
            len,
            pixels,
            width: whole(18)?.cast_signed(),
            height: whole(22)?.cast_signed(),
            bits: half(28)?,
            compression: whole(30)?,
            density: [whole(38)?, whole(42)?],
            used: whole(46)?,
        })
    }

    /// 絵の大きさ。
    ///
    /// # 契約
    /// - 拒む: 幅が 0 以下、高さが 0、1 画素を 32 ビット以上とした行と絵が 2^31 に届けば `Header` @kani(bitmap_sizes_are_bounded)
    /// - 後: 幅と、符号の無い高さ @kani(bitmap_sizes_are_bounded)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (拒む)
    #[flux_rs::spec(fn(i32, i32, u16) -> Result<Size, Fault>)]
    pub(super) fn size(width: i32, height: i32, bits: u16) -> Result<Size, Fault> {
        let deep = u32::from(bits).max(32);
        let (Ok(width), down) = (u32::try_from(width), height.unsigned_abs()) else { return Err(Fault::Header) };
        if width == 0 || down == 0 || width > 0x7fff_fff8_u32.checked_div(deep).unwrap_or(0) {
            return Err(Fault::Header);
        }
        let row = width.wrapping_mul(deep).div_ceil(32).wrapping_mul(4);
        if down >= 0x7fff_ffff_u32.checked_div(row).unwrap_or(0) {
            return Err(Fault::Header);
        }
        Ok(Size { width, height: down })
    }
}

/// BMP を読む。
///
/// # 契約
/// - 拒む: 見出しの途中で終われば `Short`、大きさは [`Header::size`]、画素が足りなければ `Pixels`、測っていない作りは `Unmeasured` @test(broken_bitmaps_answer_as_windows)
/// - 後: 上の行から並ぶ絵と、見出しとパレットの終わり (画素がすぐ後に続かなければ `None`) @test(bitmaps_match_the_measured_rules) @test(files_tell_where_they_are_read)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8]) -> Result<(Picture, Option<u64>), Unread>)]
pub(super) fn read(data: &[u8]) -> Result<(Picture, Option<u64>), Unread> {
    let header = Header::read(data)?;
    let size = Header::size(header.width, header.height, header.bits)?;
    let fields = if header.compression == 3 { Some(fields(data, header.len)?) } else { None };
    let (palette, after) = palette(data, header)?;
    let first = u64::try_from(header.pixels).map_err(|_| Fault::Short)?;
    let rest = (after == header.pixels).then_some(first);
    let [across, down] = header.density;
    let resolution = [super::png::single(inches(across)), super::png::single(inches(down))];
    let pixels = data.get(header.pixels..).unwrap_or(&[]);
    let blank = |format: Format| usize::try_from(format.row_bytes(size.width)).map(|row| vec![0; row]).map_err(|_| Fault::Pixels);
    let picture = |format, palette, rows, reads| (Picture { size, format, resolution, palette, pixels: Ok(rows), reads }, rest);
    match (header.compression, header.bits) {
        (0 | 3, _) => {}
        (1, 8) if header.height > 0 => return Ok(picture(Format::Bgr32, None, Runs::new(pixels, size, &palette).rows(blank(Format::Bgr32)?, false), Reads::Once)),
        (2, 4) if header.height > 0 => return Ok(picture(Format::Bgr32, None, Runs::new(pixels, size, &palette).rows(blank(Format::Bgr32)?, true), Reads::Once)),
        _ => return Err(Unread::Unmeasured),
    }
    let (format, fields) = format(header.bits, fields).ok_or(Unread::Unmeasured)?;
    let stride = usize::try_from(Format::row_bytes(format_of_bits(header.bits), size.width).next_multiple_of(4)).map_err(|_| Fault::Pixels)?;
    let height = usize::try_from(size.height).map_err(|_| Fault::Pixels)?;
    let whole = stride.checked_mul(height).ok_or(Fault::Pixels)?;
    let pixels = pixels.get(..whole).ok_or(Fault::Pixels)?;
    let blank = blank(format)?;
    let row = blank.len();
    let mut rows = Rows::new(blank);
    for (at, line) in (0..size.height).zip(pixels.chunks(stride.max(1))) {
        let y = if header.height < 0 { at } else { size.height.wrapping_sub(1).wrapping_sub(at) };
        rows.put(y, match fields {
            Some(fields) => spread(line, header.bits, fields, row),
            None => line.get(..row).unwrap_or(line).to_vec(),
        });
    }
    let reads = Reads::Lines {
        first,
        height: size.height,
        upward: header.height > 0,
        stride: u64::try_from(stride).map_err(|_| Fault::Pixels)?,
        row: format_of_bits(header.bits).row_bytes(size.width),
    };
    Ok(picture(format, if header.bits <= 8 { Palette::custom(palette) } else { None }, rows, reads))
}

/// 1 メートルの画素の数を、1 インチの数にする。
///
/// # 契約
/// - 後: 0 なら 96、ほかは 0.0254 を掛けた数 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: 数はどの値でも
#[flux_rs::spec(fn(u32) -> f64)]
fn inches(meter: u32) -> f64 {
    if meter == 0 { 96.0 } else { f64::from(meter) * 0.0254 }
}

/// 赤・緑・青・透明度のビットの欄。
///
/// # 契約
/// - 拒む: 欄の途中で終われば `Unmeasured`
/// - 後: 見出しの 54 バイト目からの欄。透明度の欄は長い見出しだけが持つ (無ければ 0) @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Result<[u32; 4], Unread>)]
fn fields(data: &[u8], header: usize) -> Result<Fields, Unread> {
    let at = |place: usize| dword(data, place).ok_or(Unread::Unmeasured);
    Ok([at(54)?, at(58)?, at(62)?, if header >= 108 { at(66)? } else { 0 }])
}

/// パレットの色 (不透明)。
///
/// # 契約
/// - 拒む: パレットの途中で終われば `Unmeasured`
/// - 後: 8 ビット以下の絵の色。使う数が 0 か多すぎればビット数の全ての色、8 ビットを超える絵は空。それと、パレットの終わりの位置 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8], Header) -> Result<(Vec<u32>, usize), Unread>)]
fn palette(data: &[u8], header: Header) -> Result<(Vec<u32>, usize), Unread> {
    let mut colors = Vec::new();
    let every = 1_u32.wrapping_shl(u32::from(header.bits));
    let count = if header.used == 0 || header.used > every { every } else { header.used };
    let entry = if header.len == 12 { 3_usize } else { 4 };
    let after = if header.len == 40 && header.compression == 3 { 12 } else { 0 };
    let mut at = FILE_HEADER.saturating_add(header.len).saturating_add(after);
    if header.bits > 8 {
        return Ok((colors, at));
    }
    for _ in 0..count {
        let [blue, green, red] = data.get(at..).and_then(|rest| rest.first_chunk::<3>()).copied().ok_or(Unread::Unmeasured)?;
        colors.push(u32::from_le_bytes([blue, green, red, 255]));
        at = at.saturating_add(entry);
    }
    Ok((colors, at))
}

/// 1 画素のビット数が同じ形式 (行の幅を数えるため)。
///
/// # 契約
/// - 後: ビット数が `bits` の形式 ([`format`] の受けるビット数だけを渡す) @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: ビット数はどの値でも
#[flux_rs::spec(fn(u16) -> Format)]
const fn format_of_bits(bits: u16) -> Format {
    match bits {
        1 => Format::Index(Depth::One),
        4 => Format::Index(Depth::Four),
        8 => Format::Index(Depth::Eight),
        16 => Format::Bgr555,
        24 => Format::Bgr24,
        _ => Format::Bgr32,
    }
}

/// 答える形式と、画素ごとに読み替えるビットの欄。
///
/// # 契約
/// - 拒む: 測っていないビット数と欄の組は `None`
/// - 後: 決まった並びの欄はその形式で画素をそのまま、ほかの欄は Bgr32 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: ビット数と欄はどの値でも (拒む)
#[flux_rs::spec(fn(u16, Option<[u32; 4]>) -> Option<(Format, Option<[u32; 4]>)>)]
const fn format(bits: u16, fields: Option<Fields>) -> Option<(Format, Option<Fields>)> {
    let Some(fields) = fields else {
        return match bits {
            1 | 4 | 8 | 16 | 24 | 32 => Some((format_of_bits(bits), None)),
            _ => None,
        };
    };
    let known = match (bits, fields) {
        (16, [0x7c00, 0x03e0, 0x001f, 0]) => Format::Bgr555,
        (16, [0xf800, 0x07e0, 0x001f, 0]) => Format::Bgr565,
        (32, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0]) => Format::Bgr32,
        (32, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000]) => Format::Bgra32,
        (16 | 32, fields) => return Some((Format::Bgr32, Some(fields))),
        _ => return None,
    };
    Some((known, None))
}

/// 一行の画素の欄を 8 ビットずつに広げる。
///
/// # 契約
/// - 後: 青・緑・赤・0 の並び。`row` バイトで止める @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: 行はどのバイト列でも
#[flux_rs::spec(fn(&[u8], u16, [u32; 4], usize) -> Vec<u8>)]
fn spread(line: &[u8], bits: u16, [red, green, blue, _]: Fields, row: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(row);
    let (step, high) = if bits == 16 { (2, false) } else { (4, true) };
    for pixel in line.chunks_exact(step) {
        let value = match *pixel {
            [a, b, c, d] if high => u32::from_le_bytes([a, b, c, d]),
            [a, b] => u32::from(u16::from_le_bytes([a, b])),
            _ => 0,
        };
        if out.len() < row {
            out.extend_from_slice(&[field(value, blue), field(value, green), field(value, red), 0]);
        }
    }
    out
}

/// `mask` のビットの値を 8 ビットにする。
///
/// # 契約
/// - 後: 8 ビットより狭ければビットを繰り返し、広ければ上の 8 ビット。欄が無ければ 0 @kani(bit_fields_repeat_to_eight_bits)
///
/// 篩型で絞らない: 値と欄はどの値でも
#[flux_rs::spec(fn(u32, u32) -> u8)]
pub(super) const fn field(value: u32, mask: u32) -> u8 {
    let width = mask.count_ones();
    // 左に詰めた値。狭い欄は、詰めた値を自分の幅だけ右へずらして重ねる。
    let mut filled = (value & mask).wrapping_shl(mask.leading_zeros());
    if width == 0 {
        return 0;
    }
    let mut have = width;
    while have < 8 {
        filled |= filled.wrapping_shr(have);
        have = have.wrapping_mul(2);
    }
    let [_, _, _, top] = filled.to_le_bytes();
    top
}

/// 連長圧縮の読み手。
struct Runs<'a> {
    data: &'a [u8],
    size: Size,
    palette: &'a [u32],
    /// 読む位置。
    at: usize,
    /// 左からの画素の数。
    x: usize,
    /// 下からの行。
    y: u32,
}

impl<'a> Runs<'a> {
    /// 絵の下の左から読み始める。
    ///
    /// # 契約
    /// - 後: 位置は全て 0 @test(run_lengths_match_the_measured_rules)
    ///
    /// 篩型で絞らない: データと大きさはどの値でも
    #[flux_rs::spec(fn(&[u8], Size, &[u32]) -> Self)]
    const fn new(data: &'a [u8], size: Size, palette: &'a [u32]) -> Runs<'a> {
        Runs { data, size, palette, at: 0, x: 0, y: 0 }
    }

    /// 次の 2 バイト。
    ///
    /// # 契約
    /// - 拒む: 2 バイト無ければ `None` @test(run_lengths_match_the_measured_rules)
    /// - 後: 2 バイトと、その分進んだ位置 @test(run_lengths_match_the_measured_rules)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> Option<[u8; 2]>)]
    fn pair(&mut self) -> Option<[u8; 2]> {
        let pair = *self.data.get(self.at..)?.first_chunk::<2>()?;
        self.at = self.at.saturating_add(2);
        Some(pair)
    }

    /// `values` の画素を右へ並べる。行からはみ出した分は書かない。
    ///
    /// # 契約
    /// - 後: 絵の中の画素はパレットの色で 4 バイト目が 0。位置は並べた数だけ右 @test(run_lengths_match_the_measured_rules)
    /// - 変える: self, rows
    ///
    /// 篩型で絞らない: 画素の数はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut Rows, &[u8]))]
    fn write(&mut self, rows: &mut Rows, values: &[u8]) {
        if self.y < self.size.height {
            let y = self.size.height.wrapping_sub(1).wrapping_sub(self.y);
            let mut row = rows.take(y);
            for (pixel, &value) in row.as_chunks_mut::<4>().0.iter_mut().skip(self.x).zip(values) {
                let [blue, green, red, _] = self.palette.get(usize::from(value)).copied().unwrap_or(0).to_le_bytes();
                *pixel = [blue, green, red, 0];
            }
            rows.put(y, row);
        }
        self.x = self.x.saturating_add(values.len());
    }

    /// 終わりまで読む。`blank` は 0 の一行で、`packed` なら 1 バイトに二つの番目。
    ///
    /// # 契約
    /// - 後: 終わりの印・データの終わり・絵の上の端までの画素。届かない画素は 0 @test(run_lengths_match_the_measured_rules)
    ///
    /// 篩型で絞らない: データはどのバイト列でも
    #[flux_rs::spec(fn(Self, Vec<u8>, bool) -> Rows)]
    fn rows(mut self, blank: Vec<u8>, packed: bool) -> Rows {
        let mut rows = Rows::new(blank);
        while self.y < self.size.height {
            let Some([count, value]) = self.pair() else { break };
            if count > 0 {
                let two = if packed { [value >> 4, value & 15] } else { [value; 2] };
                let run: Vec<u8> = two.into_iter().cycle().take(usize::from(count)).collect();
                self.write(&mut rows, &run);
                continue;
            }
            match value {
                0 => {
                    self.x = 0;
                    self.y = self.y.saturating_add(1);
                }
                1 => break,
                2 => {
                    let Some([right, up]) = self.pair() else { break };
                    self.x = self.x.saturating_add(usize::from(right));
                    self.y = self.y.saturating_add(u32::from(up));
                }
                count => {
                    let count = usize::from(count);
                    let bytes = if packed { count.div_ceil(2) } else { count };
                    let Some(given) = self.data.get(self.at..self.at.saturating_add(bytes)) else { break };
                    let mut run = Vec::with_capacity(count);
                    for &byte in given {
                        if packed {
                            run.extend_from_slice(&[byte >> 4, byte & 15]);
                        } else {
                            run.push(byte);
                        }
                    }
                    run.truncate(count);
                    self.write(&mut rows, &run);
                    self.at = self.at.saturating_add(bytes.next_multiple_of(2));
                }
            }
        }
        rows
    }
}
