//! BMP。
//!
//! 見出しは BITMAPCOREHEADER と、BITMAPINFOHEADER から始まる長いもの。圧縮した絵と、決まった並びでないビットの欄の絵は、
//! 意味の無い 4 バイト目が 0 の Bgr32 になる。

#[cfg(test)]
mod tests;

use sake_num::{Absent, AtLeastOne as _, OrAbsent as _};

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
    pub(super) fn size(width: i32, height: i32, bits: u16) -> Result<Size, Fault> {
        let deep = u32::from(bits).max(32);
        let (Ok(width), down) = (u32::try_from(width), height.unsigned_abs()) else { return Err(Fault::Header) };
        if width == 0 || down == 0 || width > 0x7fff_fff8 / deep.at_least_one() {
            return Err(Fault::Header);
        }
        let row = width.wrapping_mul(deep).div_ceil(32).wrapping_mul(4);
        if down >= 0x7fff_ffff / row.at_least_one() {
            return Err(Fault::Header);
        }
        Ok(Size { width, height: down })
    }
}

/// 画素より前の中身。
struct Front {
    header: Header,
    size: Size,
    /// ビットの欄の絵の欄。
    fields: Option<Fields>,
    /// パレットの色。
    palette: Vec<u32>,
    /// パレットの終わりの位置。
    after: usize,
}

/// 見出し、大きさ、ビットの欄、パレットを読む。
///
/// # 契約
/// - 拒む: [`Header::read`]・[`Header::size`]・[`fields`]・[`palette`] の拒むもの @test(broken_bitmaps_answer_as_windows)
/// - 後: 画素より前の中身 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
fn front(data: &[u8]) -> Result<Front, Unread> {
    let header = Header::read(data)?;
    let size = Header::size(header.width, header.height, header.bits)?;
    let fields = if header.compression == 3 { Some(fields(data, header.len)?) } else { None };
    let (palette, after) = palette(data, header)?;
    Ok(Front { header, size, fields, palette, after })
}

/// BMP を読む。
///
/// # 契約
/// - 拒む: 見出しの途中で終われば `Short`、大きさは [`Header::size`]、画素が足りなければ `Pixels`、測っていない作りは `Unmeasured` @test(broken_bitmaps_answer_as_windows)
/// - 後: 上の行から並ぶ絵と、見出しとパレットの終わり (画素がすぐ後に続かなければ `None`) @test(bitmaps_match_the_measured_rules) @test(files_tell_where_they_are_read)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn read(data: &[u8]) -> Result<(Picture, Option<u64>), Unread> {
    let Front { header, size, fields, palette, after } = front(data)?;
    let first = u64::try_from(header.pixels).map_err(|_| Fault::Short)?;
    let rest = (after == header.pixels).then_some(first);
    let resolution = resolution(header);
    let pixels = data.get(header.pixels..).absent(Absent::PastEnd, &[]);
    let blank = |format: Format| usize::try_from(format.row_bytes(size.width)).map(|row| vec![0; row]).map_err(|_| Fault::Pixels);
    let picture = |format, palette, rows, reads| (Picture { size, format, resolution, palette, pixels: Ok(rows), reads }, rest);
    match (header.compression, header.bits) {
        (0 | 3, _) => {}
        (1, 8) if header.height > 0 => return Ok(picture(Format::Bgr32, None, Runs::new(pixels, size, &palette).rows(blank(Format::Bgr32)?, false), Reads::Once)),
        (2, 4) if header.height > 0 => return Ok(picture(Format::Bgr32, None, Runs::new(pixels, size, &palette).rows(blank(Format::Bgr32)?, true), Reads::Once)),
        _ => return Err(Unread::Unmeasured),
    }
    let (format, fields) = format(header.bits, fields).ok_or(Unread::Unmeasured)?;
    let Laid { stride, whole } = laid(header.bits, size)?;
    let pixels = pixels.get(..whole).ok_or(Fault::Pixels)?;
    let blank = blank(format)?;
    let row = blank.len();
    let mut rows = Rows::new(blank);
    for (at, line) in (0..size.height).zip(pixels.chunks(stride.max(1))) {
        let y = if header.height < 0 { at } else { size.height.wrapping_sub(1).wrapping_sub(at) };
        rows.put(y, match fields {
            Some(fields) => spread(line, header.bits, fields, row),
            None => line.get(..row).absent(Absent::PastEnd, line).to_vec(),
        });
    }
    let reads = lines_of(header, first, stride, size)?;
    Ok(picture(format, if header.bits <= 8 { Palette::custom(palette) } else { None }, rows, reads))
}

/// 画素の並びの大きさ。
#[derive(Clone, Copy, Debug)]
struct Laid {
    /// 次の行までのバイト数。
    stride: usize,
    /// 全ての行のバイト数。
    whole: usize,
}

/// 詰めた画素の並びの大きさ。
///
/// # 契約
/// - 拒む: バイト数が数え切れなければ `Pixels` @test(bitmaps_match_the_measured_rules)
/// - 後: 4 バイトに揃えた行と、全ての行 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
fn laid(bits: u16, size: Size) -> Result<Laid, Unread> {
    let stride = usize::try_from(format_of_bits(bits).row_bytes(size.width).next_multiple_of(4)).map_err(|_| Fault::Pixels)?;
    let height = usize::try_from(size.height).map_err(|_| Fault::Pixels)?;
    let whole = stride.checked_mul(height).ok_or(Fault::Pixels)?;
    Ok(Laid { stride, whole })
}

/// 画素を写すときに読む所。
///
/// # 契約
/// - 拒む: 行の幅が数え切れなければ `Pixels` @test(files_tell_where_they_are_read)
/// - 後: 画素の始まりと行の並び @test(files_tell_where_they_are_read)
///
/// 篩型で絞らない: 見出しはどれでも (拒む)
fn lines_of(header: Header, first: u64, stride: usize, size: Size) -> Result<Reads, Unread> {
    Ok(Reads::Lines {
        first,
        height: size.height,
        upward: header.height > 0,
        stride: u64::try_from(stride).map_err(|_| Fault::Pixels)?,
        row: format_of_bits(header.bits).row_bytes(size.width),
    })
}

/// 大きさ `length` のファイルの、画素の前までを `data` に読んだ詰めた画素の BMP の絵。画素は空の行になる。
///
/// # 契約
/// - 拒む: [`read`] と同じで、画素が `length` に収まらなければ `Pixels`、圧縮した絵は `Unmeasured` @test(a_bitmap_head_tells_what_the_whole_file_tells)
/// - 後: [`read`] と同じ大きさ・形式・解像度・パレット・読む所 @test(a_bitmap_head_tells_what_the_whole_file_tells)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn head(data: &[u8], length: u64) -> Result<Picture, Unread> {
    let Front { header, size, fields, palette, after: _ } = front(data)?;
    if header.compression != 0 && header.compression != 3 {
        return Err(Unread::Unmeasured);
    }
    let (format, _) = format(header.bits, fields).ok_or(Unread::Unmeasured)?;
    let Laid { stride, whole } = laid(header.bits, size)?;
    let first = u64::try_from(header.pixels).map_err(|_| Fault::Short)?;
    let whole = u64::try_from(whole).map_err(|_| Fault::Pixels)?;
    if first.saturating_add(whole) > length {
        return Err(Fault::Pixels.into());
    }
    let row = usize::try_from(format.row_bytes(size.width)).map_err(|_| Fault::Pixels)?;
    let resolution = resolution(header);
    let palette = if header.bits <= 8 { Palette::custom(palette) } else { None };
    Ok(Picture { size, format, resolution, palette, pixels: Ok(Rows::new(vec![0; row])), reads: lines_of(header, first, stride, size)? })
}

/// 画素の前までの `data` の BMP の、上から順に並べた行 `rows` (一行は行のバイト数) だけを持つ絵。
///
/// # 契約
/// - 拒む: [`read`] と同じ @test(rows_of_a_bitmap_make_a_picture_of_those_rows)
/// - 後: 高さが行の数の、[`read`] と同じ形式の絵 @test(rows_of_a_bitmap_make_a_picture_of_those_rows)
///
/// 篩型で絞らない: バイト列はどれでも (拒む)
pub(super) fn cut(data: &[u8], rows: &[&[u8]]) -> Result<Picture, Unread> {
    let header = Header::read(data)?;
    let size = Header::size(header.width, header.height, header.bits)?;
    let Laid { stride, .. } = laid(header.bits, size)?;
    let count = i32::try_from(rows.len()).map_err(|_| Fault::Pixels)?;
    let mut file = data.to_vec();
    let start = header.pixels.max(file.len());
    file.resize(start, 0);
    // 下の行から並ぶファイルは、下の行を先に置く。
    let mut ordered = rows.to_vec();
    if header.height > 0 {
        ordered.reverse();
    }
    for row in ordered {
        let end = file.len().saturating_add(stride);
        file.extend_from_slice(row);
        file.resize(end, 0);
    }
    let offset = u32::try_from(start).map_err(|_| Fault::Pixels)?.to_le_bytes();
    patch(&mut file, 10, &offset);
    let height = if header.height > 0 { count } else { count.saturating_neg() };
    if header.len == 12 {
        patch(&mut file, 20, &u16::try_from(height).map_err(|_| Fault::Pixels)?.to_le_bytes());
    } else {
        patch(&mut file, 22, &height.to_le_bytes());
    }
    read(&file).map(|(picture, _)| picture)
}

/// `file` の `at` からを `bytes` にする。
///
/// # 契約
/// - 後: 収まる分だけ書き換える @test(rows_of_a_bitmap_make_a_picture_of_those_rows)
/// - 変える: file
///
/// 篩型で絞らない: 位置はどの値でも
fn patch(file: &mut [u8], at: usize, bytes: &[u8]) {
    for (held, byte) in file.iter_mut().skip(at).zip(bytes) {
        *held = *byte;
    }
}

/// 横と縦の、1 インチの画素の数。
///
/// # 契約
/// - 後: 見出しの密度を [`inches`] にした単精度の数 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: 見出しはどれでも
fn resolution(header: Header) -> [f64; 2] {
    let [across, down] = header.density;
    [super::png::single(inches(across)), super::png::single(inches(down))]
}

/// 1 メートルの画素の数を、1 インチの数にする。
///
/// # 契約
/// - 後: 0 なら 96、ほかは 0.0254 を掛けた数 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: 数はどの値でも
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
                let [blue, green, red, _] = self.palette.get(usize::from(value)).copied().absent(Absent::PastEnd, 0).to_le_bytes();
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
