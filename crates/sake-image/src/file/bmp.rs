//! BMP。
//!
//! 見出しは BITMAPCOREHEADER と、BITMAPINFOHEADER から始まる長いもの。圧縮した絵と、決まった並びでないビットの欄の絵は、
//! 意味の無い 4 バイト目が 0 の Bgr32 になる。

#[cfg(kani)]
pub(super) use bits::field;

#[cfg(test)]
mod tests;

use sake_num::{Absent, AtLeastOne as _, OrAbsent as _};

use super::{Fault, Picture, Reads, Rows, Unread, dword, word};
use crate::{Depth, Format, Palette, Size};

mod runs;
mod bits;
mod header;

use runs::{Runs};
use bits::{format, format_of_bits, spread};
pub(super) use header::{Header};
use header::{Front, front};

/// ファイルの見出しの長さ。
const FILE_HEADER: usize = 14;
/// 三つの色と透明度のビットの欄。
type Fields = [u32; 4];

/// BMP を読む。
///
/// # 契約
/// - 拒む: 見出しの途中で終われば `Short`、大きさは [`Header::size`]、画素が足りなければ `Pixels`、測っていない作りは `Unmeasured` @test(broken_bitmaps_answer_as_windows)
/// - 後: 上の行から並ぶ絵と、見出しとパレットの終わり (画素がすぐ後に続かなければ `None`) @test(bitmaps_match_the_measured_rules) @test(files_tell_where_they_are_read)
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
fn patch(file: &mut [u8], at: usize, bytes: &[u8]) {
    for (held, byte) in file.iter_mut().skip(at).zip(bytes) {
        *held = *byte;
    }
}

/// 横と縦の、1 インチの画素の数。
///
/// # 契約
/// - 後: 見出しの密度を [`inches`] にした単精度の数 @test(bitmaps_match_the_measured_rules)
fn resolution(header: Header) -> [f64; 2] {
    let [across, down] = header.density;
    [super::png::single(inches(across)), super::png::single(inches(down))]
}

/// 1 メートルの画素の数を、1 インチの数にする。
///
/// # 契約
/// - 後: 0 なら 96、ほかは 0.0254 を掛けた数 @test(bitmaps_match_the_measured_rules)
fn inches(meter: u32) -> f64 {
    if meter == 0 { 96.0 } else { f64::from(meter) * 0.0254 }
}

impl<'a> Runs<'a> {
    /// 絵の下の左から読み始める。
    ///
    /// # 契約
    /// - 後: 位置は全て 0 @test(run_lengths_match_the_measured_rules)
    const fn new(data: &'a [u8], size: Size, palette: &'a [u32]) -> Runs<'a> {
        Runs { data, size, palette, at: 0, x: 0, y: 0 }
    }

    /// 次の 2 バイト。
    ///
    /// # 契約
    /// - 拒む: 2 バイト無ければ `None` @test(run_lengths_match_the_measured_rules)
    /// - 後: 2 バイトと、その分進んだ位置 @test(run_lengths_match_the_measured_rules)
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
