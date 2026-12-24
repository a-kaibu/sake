//! JPEG。
//!
//! 走査の解読は zune-jpeg (算術符号・段階のある絵・縮めた読み方を持つ)。初めの走査までの見出しは自前で読み、作る段の答え (大きさ・
//! 形式・解像度・拒み方) と画素の並びを Windows の読み手に合わせる (guest/wicjpeg.golden)。

mod groups;
mod parser;
mod source;
#[cfg(test)]
mod tests;

pub use self::groups::{Groups, Reading};
use self::parser::Parser;
use super::{Fault, Picture, Reads, Rows, Unread};
use crate::{Format, Size};
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;
use zune_jpeg::{JpegDecoder, JpegScale};

/// 名乗り。
pub(super) const SIGNATURE: &[u8] = &[0xff, 0xd8];
/// 一辺の上限。
const LARGEST: u16 = 65_500;
/// 部品の数の上限。
const UNIT: usize = 10;
/// 部品の標本の総数の上限。これを超える絵は、Windows の 32 ビットの番地に収まらない。
const ROOM: u64 = 1 << 30;

/// ジグザグの番目ごとの、行の順の位置。63 を越える番目は終わりの係数。
pub(super) const ORDER: [usize; 80] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56,
    57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63, 63, 63, 63, 63, 63, 63,
    63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
];

/// JPEG を縮めて読む割合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shrink {
    /// 元の大きさ。
    Whole,
    /// 2 分の 1。
    Half,
    /// 4 分の 1。
    Quarter,
    /// 8 分の 1。
    Eighth,
}

impl Shrink {
    /// 区画の一辺の標本の数。
    ///
    /// # 契約
    /// - 後: 8 を割合で割った数 @kani(jpegs_shrink_by_halves)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> usize)]
    pub(super) const fn unit(self) -> usize {
        match self {
            Shrink::Whole => 8,
            Shrink::Half => 4,
            Shrink::Quarter => 2,
            Shrink::Eighth => 1,
        }
    }

    /// `size` の絵を縮めた大きさ。
    ///
    /// # 契約
    /// - 後: 割合で割って切り上げた幅と高さ @kani(jpegs_shrink_by_halves) @test(shrunk_jpegs_match_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Self, Size) -> Size)]
    pub const fn size(self, size: Size) -> Size {
        let by = match self {
            Shrink::Whole => 1,
            Shrink::Half => 2,
            Shrink::Quarter => 4,
            Shrink::Eighth => 8,
        };
        Size { width: size.width.div_ceil(by), height: size.height.div_ceil(by) }
    }

    /// `whole` の絵を `wanted` に縮めるとき、Windows の大きさの変換が JPEG を読む割合。
    ///
    /// # 契約
    /// - 後: 縮めた絵が幅も高さも `wanted` 以上の、一番小さい割合。無ければ元の大きさ @kani(jpegs_shrink_by_halves) @test(shrunk_jpegs_match_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Size, Size) -> Self)]
    pub const fn closest(whole: Size, wanted: Size) -> Shrink {
        if Shrink::Eighth.size(whole).covers(wanted) {
            Shrink::Eighth
        } else if Shrink::Quarter.size(whole).covers(wanted) {
            Shrink::Quarter
        } else if Shrink::Half.size(whole).covers(wanted) {
            Shrink::Half
        } else {
            Shrink::Whole
        }
    }
}

/// 画素の色の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Colors {
    Gray,
    Rgb,
    /// 明るさと色の差。
    Light,
    /// 四つの部品 (CMYK か、明るさと色の差に黒)。
    Ink,
}

/// 部品。
#[derive(Clone, Copy, Debug)]
struct Part {
    id: u8,
    across: usize,
    down: usize,
    /// 区画の一辺の標本の数。縮めて読むと、細かい部品ほど小さい。
    side: usize,
}

/// 絵の見出し。
#[derive(Clone, Debug)]
struct Frame {
    width: u16,
    height: u16,
    precision: u8,
    lossless: bool,
    parts: Vec<Part>,
    /// 一番細かい部品の、区画の一辺の標本の数。
    unit: usize,
}

impl Frame {
    /// 部品の細かさの、横と縦の最大。
    ///
    /// # 契約
    /// - 後: 部品が無ければ 1 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 部品はどれでも
    #[flux_rs::spec(fn(&Self) -> (usize, usize))]
    fn finest(&self) -> (usize, usize) {
        (self.parts.iter().map(|part| part.across).max().unwrap_or(1), self.parts.iter().map(|part| part.down).max().unwrap_or(1))
    }
}

impl Frame {
    /// 行を飛ばして読むと前の組が残る絵の、行の組。
    ///
    /// # 契約
    /// - 拒む: 縦に粗い部品が無いか、前後の行を見る部品 (縦がちょうど二倍で、横が同じか、横もちょうど二倍で 2 より広く、縮めて 1 標本には
    ///   しない) があれば `None` @test(skipped_rows_match_windows)
    /// - 後: 一番細かい部品の縦の数の組 @test(skipped_rows_match_windows)
    ///
    /// 篩型で絞らない: 部品はどれでも
    #[flux_rs::spec(fn(&Self) -> Option<Groups>)]
    fn groups(&self) -> Option<Groups> {
        let (across, down) = self.finest();
        let (across, tall) = (across.wrapping_mul(self.unit), down.wrapping_mul(self.unit));
        for part in &self.parts {
            let (wide, high) = (part.across.wrapping_mul(part.side), part.down.wrapping_mul(part.side));
            let width = usize::from(self.width).wrapping_mul(wide).div_ceil(self.finest().0.wrapping_mul(8).max(1));
            let sharp = wide == across || (wide.wrapping_mul(2) == across && width > 2);
            if self.unit > 1 && high.wrapping_mul(2) == tall && sharp {
                return None;
            }
        }
        let tall = u32::try_from(down).ok()?;
        if tall > 1 { Some(Groups { tall, unit: tall.wrapping_mul(u32::try_from(self.unit).ok()?) }) } else { None }
    }
}

/// JPEG を読む。
///
/// # 契約
/// - 拒む: 初めの走査までの見出しの誤りは `Empty`、番地に収まらない大きさは `Unmeasured` @test(broken_jpegs_answer_as_windows)
/// - 後: `shrink` に縮めた絵。走査の誤りは画素の答えの `Pixels` になる @test(jpegs_match_the_reference) @test(shrunk_jpegs_match_windows) @test(broken_jpegs_answer_as_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8], Shrink) -> Result<Picture, Unread>)]
pub(super) fn read(data: &[u8], shrink: Shrink) -> Result<Picture, Unread> {
    let mut parser = Parser::new(data);
    parser.markers().map_err(|_| Fault::Empty)?;
    let Some(frame) = parser.frame.take() else { return Err(Fault::Empty.into()) };
    let frame = laid(frame, shrink).ok_or(Fault::Empty)?;
    let size = shrink.size(Size { width: u32::from(frame.width), height: u32::from(frame.height) });
    let samples = u64::from(size.width).saturating_mul(u64::from(size.height));
    if frame.parts.iter().fold(0_u64, |room, _| room.saturating_add(samples)) > ROOM {
        return Err(Unread::Unmeasured);
    }
    let format = match frame.parts.len() {
        1 => Format::Gray8,
        4 => Format::Cmyk32,
        _ => Format::Bgr24,
    };
    let resolution = resolution(parser.density);
    let groups = frame.groups();
    let pixels = pixels(data, &frame, parser.colors(&frame), shrink, size);
    Ok(Picture { size, format, resolution, palette: None, pixels, reads: Reads::Blocks { groups } })
}

/// JFIF の見出しの、1 インチの画素の数。
///
/// # 契約
/// - 後: 単位が無いか違えば 96、1 センチの数なら 2.54 倍 (単精度) @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(Option<(u8, u16, u16)>) -> [f64; 2])]
fn resolution(density: Option<(u8, u16, u16)>) -> [f64; 2] {
    match density {
        Some((1, x, y)) => [f64::from(x), f64::from(y)],
        Some((2, x, y)) => [x, y].map(|value| f64::from(f32::from(value) * 2.54)),
        Some(_) | None => [96.0; 2],
    }
}

/// 見出しの値を確かめて、部品ごとの区画の一辺の標本の数を決める。
///
/// # 契約
/// - 拒む: 大きすぎる辺、8 と 12 と 16 でない精度、10 個を超える部品、1 から 4 でない細かさは `None` @test(broken_jpegs_answer_as_windows)
/// - 後: 粗い部品は、縦も横も割り切れるだけ大きく読む @test(skipped_rows_match_windows)
///
/// 篩型で絞らない: 見出しはどの値でも (拒む)
#[flux_rs::spec(fn(Frame, Shrink) -> Option<Frame>)]
fn laid(mut frame: Frame, shrink: Shrink) -> Option<Frame> {
    if frame.width > LARGEST || frame.height > LARGEST || frame.parts.len() > UNIT {
        return None;
    }
    let sound = if frame.lossless { (2..=16).contains(&frame.precision) } else { matches!(frame.precision, 8 | 12 | 16) };
    if !sound || frame.parts.iter().any(|part| !(1..=4).contains(&part.across) || !(1..=4).contains(&part.down)) {
        return None;
    }
    let (across, down) = frame.finest();
    frame.unit = shrink.unit();
    for part in &mut frame.parts {
        part.side = frame.unit;
        while part.side < 8 && fits_twice(across.wrapping_mul(frame.unit), part.across.wrapping_mul(part.side)) && fits_twice(down.wrapping_mul(frame.unit), part.down.wrapping_mul(part.side)) {
            part.side = part.side.wrapping_mul(2);
        }
    }
    Some(frame)
}

/// `whole` が `part` の二倍で割り切れるか。
///
/// # 契約
/// - 後: 部品の区画を二倍に大きく読んでも、絵を割り切れるなら真 @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: 数はどの値でも (0 では割り切れない)
#[flux_rs::spec(fn(usize, usize) -> bool)]
const fn fits_twice(whole: usize, part: usize) -> bool {
    whole.is_multiple_of(part.saturating_mul(2))
}

impl Parser<'_> {
    /// 部品の色。
    ///
    /// # 契約
    /// - 拒む: 一つ、三つ、四つでない部品は `None` @test(broken_jpegs_answer_as_windows)
    /// - 後: 三つなら JFIF、Adobe、部品の名前の順に見る @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&Self, &Frame) -> Option<Colors>)]
    fn colors(&self, frame: &Frame) -> Option<Colors> {
        match frame.parts.len() {
            1 => Some(Colors::Gray),
            3 if self.density.is_some() => Some(Colors::Light),
            3 => {
                let named = self.transform.is_none() && frame.parts.iter().map(|part| part.id).eq(*b"RGB");
                Some(if named || self.transform == Some(0) { Colors::Rgb } else { Colors::Light })
            }
            4 => Some(Colors::Ink),
            _ => None,
        }
    }
}

/// 走査を解読して、Windows の並びの画素の行にする。
///
/// # 契約
/// - 拒む: 読まない作り (可逆、12 ビット、二つか五つ以上の部品、割り切れない細かさ、横が 3 の細かさ) と、解読できない走査は
///   `Pixels` @test(broken_jpegs_answer_as_windows)
/// - 後: 灰色、BGR、インクの量の CMYK の行 @test(jpegs_match_the_reference) @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: 見出しはどの値でも (拒む)
#[flux_rs::spec(fn(&[u8], &Frame, Option<Colors>, Shrink, Size) -> Result<Rows, Fault>)]
fn pixels(data: &[u8], frame: &Frame, colors: Option<Colors>, shrink: Shrink, size: Size) -> Result<Rows, Fault> {
    let (across, down) = frame.finest();
    let sound = !frame.lossless && frame.precision == 8 && frame.parts.iter().all(|part| across.is_multiple_of(part.across) && down.is_multiple_of(part.down));
    if !sound {
        return Err(Fault::Pixels);
    }
    let colors = colors.ok_or(Fault::Pixels)?;
    let (out, step) = match colors {
        Colors::Gray => (ColorSpace::Luma, 1),
        // RGB の部品の絵は、zune では BGR に直せないので RGB で受けて並べ替える。
        Colors::Rgb => (ColorSpace::RGB, 3),
        Colors::Light => (ColorSpace::BGR, 3),
        Colors::Ink => (ColorSpace::CMYK, 4),
    };
    let largest = usize::from(LARGEST);
    let options = DecoderOptions::default().set_strict_mode(false).set_max_width(largest).set_max_height(largest).jpeg_set_out_colorspace(out);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(data), options);
    let scale = match shrink {
        Shrink::Whole => None,
        Shrink::Half => Some(JpegScale::Half),
        Shrink::Quarter => Some(JpegScale::Quarter),
        Shrink::Eighth => Some(JpegScale::Eighth),
    };
    let mut decoded = match scale {
        None => decoder.decode().map_err(|_| Fault::Pixels)?,
        Some(scale) => {
            decoder.decode_headers().map_err(|_| Fault::Pixels)?;
            let mut decoded = vec![0; decoder.scaled_output_buffer_size(scale).ok_or(Fault::Pixels)?];
            decoder.decode_scaled_into(scale, &mut decoded).map_err(|_| Fault::Pixels)?;
            decoded
        }
    };
    match colors {
        // zune は白を 255 とする値を返し、Windows はインクの量を答える。
        Colors::Ink => decoded.iter_mut().for_each(|byte| *byte = !*byte),
        Colors::Rgb => decoded.as_chunks_mut::<3>().0.iter_mut().for_each(|pixel| pixel.reverse()),
        Colors::Gray | Colors::Light => {}
    }
    let len = usize::try_from(size.width).map_err(|_| Fault::Pixels)?.checked_mul(step).filter(|&len| len > 0).ok_or(Fault::Pixels)?;
    let mut rows = Rows::new(vec![0; len]);
    for (y, row) in (0..size.height).zip(decoded.chunks_exact(len)) {
        rows.put(y, row.to_vec());
    }
    Ok(rows)
}
