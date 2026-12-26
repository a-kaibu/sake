//! 絵の大きさの変換 (WIC の IWICBitmapScaler の五つの補間)。
//!
//! 出力の画素は、一つずつ源の画素だけから決まる。だから出力の一部は、源の読む行 ([`Part::reads`]) だけを受け取って作れる。
//! 計算は横、縦の順で、最近傍はそのまま、線形と三次は整数、面積の平均 (Fant) と高品質の三次は単精度で足す。
//! 規則は Windows の答え (kikizake の wicscale の記録) で決めた。

mod order;
#[cfg(kani)]
mod proofs;
mod taps;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use std::rc::Rc;

pub use self::order::Held;
use self::order::{Order, Origin, Placed, columns, order};
use self::taps::{Side, Tap, cubic, fant, high_quality, linear, nearest};
use crate::convert::{Conversion, Refused};
use crate::linear::whole;
use crate::palette::Palette;
use crate::place::{Rect, Size, index};
use crate::Format;

/// 補間の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Interpolation {
    /// 出力の画素の右下の端の下にある画素。
    #[save(1)]
    Nearest,
    /// 二つずつの画素の線形の補間。
    #[save(2)]
    Linear,
    /// 四つずつの画素の三次の補間。
    #[save(3)]
    Cubic,
    /// 出力の画素に写る全ての画素の平均。
    #[save(4)]
    Fant,
    /// 縮小の比に合わせて広がる三次の補間。
    #[save(5)]
    HighQualityCubic,
}

/// 大きさの変換を作れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleRefused {
    /// 計算する形式へ変えられない。
    Conversion(Refused),
    /// 答えが単精度の小数の形式になる (16 ビットの灰色と、透明度つきの 64 ビットの Fant)。
    FloatAnswer,
    /// 一辺が 0 か、2^24 を超える (単精度の計算が画素の番目を区別できない)。
    Extent,
}

/// 一辺の上限。
const EXTENT: u32 = 1 << 24;

/// 計算する形式での、一つの画素の値の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Layout {
    /// 色の数。
    #[save(1)]
    channels: usize,
    /// 一つの色が 16 ビットか。
    #[save(2)]
    wide: bool,
    /// 計算の前に三色へ透明度を掛け、後で割るか (透明度つきの 64 ビット)。
    #[save(3)]
    multiplies: bool,
}

/// 大きさの変換。
#[derive(Clone, Debug, Save)]
pub struct Scaler {
    #[save(1)]
    mode: Interpolation,
    #[save(2)]
    source: Size,
    #[save(3)]
    target: Size,
    #[save(4)]
    into: Conversion,
    #[save(5)]
    out: Conversion,
    #[save(6)]
    layout: Layout,
}

/// 出力の一部の作り方。
#[derive(Clone, Debug)]
enum Plan {
    /// 画素をそのまま取る。
    Taken(Vec<u32>),
    /// 整数の重さ。真なら三次。
    Fixed(Vec<[Tap<i32>; 4]>, Vec<[Tap<i32>; 4]>, bool),
    /// 単精度の重さ。真なら横の和を四つの列に分ける (色が一つの高品質の三次)。
    Float(Vec<Vec<Tap<f32>>>, Vec<Vec<Tap<f32>>>, bool),
}

/// 出力の一部。源の [`Part::reads`] の画素と、前の写しから残る行から作る。
#[derive(Debug)]
pub struct Part<'a> {
    scaler: &'a Scaler,
    /// 作る出力の矩形。
    shown: Rect,
    /// 読む源の、横の初めと終わりの番目。
    columns: (u32, u32),
    order: Order,
    plan: Plan,
}

/// 計算に使う源の行。
struct Lines<'a> {
    /// 値の並び。前の写しから残る行の後に、読んだ行。
    rows: &'a [Vec<u16>],
    /// 残る行の数。
    held: usize,
    /// 初めの列の番目。
    left: u32,
}

impl Lines<'_> {
    /// `placed` の場所 `at` の行の、[`Lines::rows`] の番目。
    ///
    /// # 契約
    /// - 後: その行の番目。場所が無ければ並びの外 @test(kept_rows_show_the_old_pixels)
    ///
    /// 篩型で絞らない: 場所はどの値でも (外は無い)
    fn at(&self, placed: &Placed, at: usize) -> usize {
        match placed.from.get(at) {
            Some(&Origin::Held(at)) => at,
            Some(&Origin::Read(at)) => self.held.saturating_add(at),
            None => usize::MAX,
        }
    }
}

/// 計算する形式と、答える形式。
///
/// # 契約
/// - 拒む: 答えが単精度の小数になる組なら `FloatAnswer` @test(formats_match_the_measured_ones)
/// - 後: 計算する形式と答える形式 @test(formats_match_the_measured_ones)
///
/// 篩型で絞らない: 列挙の値だけ
const fn formats(mode: Interpolation, from: Format) -> Result<(Format, Format), ScaleRefused> {
    let own = matches!(mode, Interpolation::HighQualityCubic);
    let fant = matches!(mode, Interpolation::Fant);
    Ok(match from {
        Format::Gray16 | Format::Rgba64 if fant => return Err(ScaleRefused::FloatAnswer),
        Format::Gray16 | Format::Rgb48 | Format::Rgba64 | Format::Alpha8 | Format::Rgb32 | Format::Prgba32 if own => (from, from),
        Format::Rgba32 if own => (Format::Prgba32, Format::Rgba32),
        Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Pbgra32 => (from, from),
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 => (Format::Gray8, Format::Gray8),
        Format::Bgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Alpha8 => (Format::Pbgra32, Format::Bgra32),
        Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Index(_) => {
            (Format::Pbgra32, Format::Pbgra32)
        }
    })
}

impl Layout {
    /// 計算する形式 `format` の並び。
    ///
    /// # 契約
    /// - 後: 色の数と幅 @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    const fn of(format: Format) -> Layout {
        let wide = matches!(format, Format::Gray16 | Format::Rgb48 | Format::Rgba64);
        let channels = match format {
            Format::Gray8 | Format::Alpha8 | Format::Gray16 => 1,
            Format::Bgr24 | Format::Rgb24 | Format::Rgb48 => 3,
            Format::BlackWhite
            | Format::Gray2
            | Format::Gray4
            | Format::Bgr555
            | Format::Bgr565
            | Format::Bgr32
            | Format::Bgra32
            | Format::Pbgra32
            | Format::Rgb32
            | Format::Rgba32
            | Format::Prgba32
            | Format::Rgba64
            | Format::Cmyk32
            | Format::Index(_) => 4,
        };
        Layout { channels, wide, multiplies: matches!(format, Format::Rgba64) }
    }

    /// 詰めた一行を値の並びにして足す。
    ///
    /// # 契約
    /// - 後: 色ごとの値。`multiplies` なら三色は透明度を掛けて上の 16 ビット @test(pictures_match_the_measured_rules)
    /// - 変える: samples
    ///
    /// 篩型で絞らない: 全ての値を受ける
    #[flux_rs::spec(fn(Self, &[u8], &mut Vec<u16>))]
    fn read(self, row: &[u8], samples: &mut Vec<u16>) {
        if !self.wide {
            for &byte in row {
                samples.push(u16::from(byte));
            }
            return;
        }
        for pixel in row.as_chunks::<2>().0.chunks(self.channels.max(1)) {
            let alpha = match pixel {
                [_, _, _, alpha] if self.multiplies => Some(u16::from_le_bytes(*alpha)),
                _ => None,
            };
            for (at, &word) in pixel.iter().enumerate() {
                let word = u16::from_le_bytes(word);
                samples.push(match alpha {
                    Some(alpha) if at < 3 => high_half(u32::from(word).wrapping_mul(u32::from(alpha))),
                    _ => word,
                });
            }
        }
    }

    /// 値の並びの一行を詰める。
    ///
    /// # 契約
    /// - 後: 詰めた画素。`multiplies` なら三色は 65536 倍を透明度で割って切り捨て、65535 で止める (透明なら 0) @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 全ての値を受ける
    fn write(self, samples: &[u16]) -> Vec<u8> {
        let mut row = Vec::new();
        for pixel in samples.chunks(self.channels.max(1)) {
            let alpha = match *pixel {
                [_, _, _, alpha] if self.multiplies => Some(alpha),
                _ => None,
            };
            for (at, &value) in pixel.iter().enumerate() {
                let value = match alpha {
                    Some(alpha) if at < 3 => divided(value, alpha),
                    _ => value,
                };
                let [low, high] = value.to_le_bytes();
                row.push(low);
                if self.wide {
                    row.push(high);
                }
            }
        }
        row
    }
}

/// 32 ビットの値の上の 16 ビット。
///
/// # 契約
/// - 後: 65536 で割って切り捨てた値 @kani(halves_multiply_and_divide)
///
/// 篩型で絞らない: 全ての値を受ける
const fn high_half(value: u32) -> u16 {
    let [_, _, low, high] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 透明度を掛けた 16 ビットの値から、掛ける前の値を求める。
///
/// # 契約
/// - 後: 65536 倍を透明度で割って切り捨て、65535 で止めた値。透明なら 0 @kani(halves_multiply_and_divide)
///
/// 篩型で絞らない: 全ての値を受ける
fn divided(value: u16, alpha: u16) -> u16 {
    let quotient = u32::from(value).wrapping_shl(16).checked_div(u32::from(alpha)).absent(Absent::DividedByZero, 0).min(0xffff);
    let [low, high, _, _] = quotient.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 単精度の和を、`top` までの整数にする。
///
/// # 契約
/// - 後: 0 より小さければ 0、`top` 以上なら `top`、間は単精度で 0.5 を足して切り捨てた値 @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
fn rounded(value: f32, top: u16) -> u16 {
    if value < 0.0 {
        return 0;
    }
    if value >= f32::from(top) {
        return top;
    }
    let [low, high, _, _] = whole(f64::from(value + 0.5)).to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 一行 (番目 `first` から始まる) の、出力の画素 `taps` の色 `channel` の和。
///
/// # 契約
/// - 後: 重さと値の積を順に足した和。`lanes` で五つ以上なら四つの列に分けて足し、余りの二つを列 0 と 1 に、最後の一つを列 0 に足して、(0 + 2) + (1 + 3) @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
fn summed(taps: &[Tap<f32>], first: u32, row: &[u16], channels: usize, channel: usize, lanes: bool) -> f32 {
    let value = |tap: &Tap<f32>| tap.weight * f32::from(sample(row, tap.at.wrapping_sub(first), channels, channel));
    let mut sums = [0.0_f32; 4];
    if !lanes || taps.len() < 5 {
        let mut sum = 0.0;
        for tap in taps {
            sum += value(tap);
        }
        return sum;
    }
    let (groups, rest) = taps.as_chunks::<4>();
    for group in groups {
        for (sum, tap) in sums.iter_mut().zip(group) {
            *sum += value(tap);
        }
    }
    for pair in rest.chunks(2) {
        for (sum, tap) in sums.iter_mut().zip(pair) {
            *sum += value(tap);
        }
    }
    let [a, b, c, d] = sums;
    (a + c) + (b + d)
}

/// 並びの画素 `at` の色 `channel` の値。
///
/// # 契約
/// - 後: その値。並びの外なら 0 @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 番目はどの値でも (外は 0)
fn sample(row: &[u16], at: u32, channels: usize, channel: usize) -> u16 {
    row.get(index(at).wrapping_mul(channels).wrapping_add(channel)).copied().absent(Absent::PastEnd, 0)
}

/// 0 から 255 で止めた値。
///
/// # 契約
/// - 後: 0 から 255 @kani(sums_are_held_to_bytes)
///
/// 篩型で絞らない: 全ての値を受ける
const fn held(value: i32) -> i32 {
    if value < 0 {
        0
    } else if value > 255 {
        255
    } else {
        value
    }
}

impl Scaler {
    /// 形式 `from` (パレット `palette`) の大きさ `source` の絵を、大きさ `target` にする変換。
    ///
    /// # 契約
    /// - 拒む: 一辺が 0 か 2^24 を超えるか、答えが単精度の小数になるか、計算する形式へ変えられなければ断る @test(refusals_name_their_reason)
    /// - 後: 大きさの変換 @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (拒む)
    pub fn new(mode: Interpolation, from: Format, palette: Option<&Palette>, source: Size, target: Size) -> Result<Scaler, ScaleRefused> {
        for side in [source.width, source.height, target.width, target.height] {
            if side == 0 || side > EXTENT {
                return Err(ScaleRefused::Extent);
            }
        }
        let (work, answer) = formats(mode, from)?;
        let into = Conversion::new(from, palette, work, None).map_err(ScaleRefused::Conversion)?;
        let out = Conversion::new(work, None, answer, None).map_err(ScaleRefused::Conversion)?;
        Ok(Scaler { mode, source, target, into, out, layout: Layout::of(work) })
    }

    /// 形式 `from` を `mode` で変換するときの、答える形式。
    ///
    /// # 契約
    /// - 拒む: 答えが単精度の小数になれば断る @test(refusals_name_their_reason)
    /// - 後: [`Scaler::new`] の作る物の [`Scaler::format`] @test(formats_match_the_measured_ones)
    ///
    /// 篩型で絞らない: 形式はどの値でも (拒む)
    pub fn answering(mode: Interpolation, from: Format) -> Result<Format, ScaleRefused> {
        Ok(formats(mode, from)?.1)
    }

    /// 答える形式。
    ///
    /// # 契約
    /// - 後: 作る画素の形式 @test(formats_match_the_measured_ones)
    #[must_use]
    pub const fn format(&self) -> Format {
        self.out.to()
    }

    /// 源の大きさ。
    ///
    /// # 契約
    /// - 後: 作ったときの源の大きさ @test(pictures_match_the_measured_rules)
    #[must_use]
    pub const fn source_size(&self) -> Size {
        self.source
    }

    /// 源の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの源の形式 @test(formats_match_the_measured_ones)
    #[must_use]
    pub const fn source_format(&self) -> Format {
        self.into.from()
    }

    /// 出力の大きさ。
    ///
    /// # 契約
    /// - 後: 作ったときの先の大きさ @test(pictures_match_the_measured_rules)
    #[must_use]
    pub const fn size(&self) -> Size {
        self.target
    }

    /// 幅 `width` の、源と同じ大きさの出力の行 `source` を、答える形式にする。
    ///
    /// # 契約
    /// - 後: 計算する形式を通した、答える形式の行 @test(rows_of_the_same_size_only_change_their_format)
    ///
    /// 篩型で絞らない: 並びの長さはどの値でも (足りない所は 0)
    #[must_use]
    pub fn converted(&self, width: u32, source: &[u8]) -> Vec<u8> {
        let (read, work, answer) = (Row::new(self.into.from(), width), Row::new(self.into.to(), width), Row::new(self.out.to(), width));
        let mut out = Vec::new();
        for line in source.chunks(read.bytes) {
            let (mut middle, mut row) = (vec![0; work.bytes], vec![0; answer.bytes]);
            self.into.row(width, line, &mut middle);
            self.out.row(width, &middle, &mut row);
            out.extend_from_slice(&row);
        }
        out
    }

    /// 出力の矩形 `shown` の、前の写しから `held` が残るときの作り方。
    ///
    /// # 契約
    /// - 拒む: `shown` が空か、出力からはみ出せば `None` @test(parts_are_parts_of_the_whole)
    /// - 後: 読む源の行の順と、作り方 @test(parts_are_parts_of_the_whole) @test(rows_are_read_in_the_order_of_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    #[must_use]
    pub fn part(&self, shown: Rect, held: &Held) -> Option<Part<'_>> {
        if shown.size.width == 0 || shown.size.height == 0 || !self.target.holds(shown) {
            return None;
        }
        let across = Side { from: self.source.width, to: self.target.width, start: shown.x, count: shown.size.width };
        let down = Side { from: self.source.height, to: self.target.height, start: shown.y, count: shown.size.height };
        let plan = match self.mode {
            Interpolation::Nearest => Plan::Taken(nearest(across)),
            Interpolation::Linear => Plan::Fixed(linear(across), linear(down), false),
            Interpolation::Cubic => Plan::Fixed(cubic(across), cubic(down), true),
            Interpolation::Fant => Plan::Float(fant(across), fant(down), false),
            Interpolation::HighQualityCubic => Plan::Float(high_quality(across), high_quality(down), self.layout.channels == 1),
        };
        let order = order(self.mode, (shown.x, shown.size.width), down, held);
        Some(Part { scaler: self, shown, columns: columns(self.mode, across), order, plan })
    }
}

impl Part<'_> {
    /// 読む源の矩形の順。どれも一行。
    ///
    /// # 契約
    /// - 後: 源に収まる、一行ずつの矩形。同じ行を二度読むこともあり、全ての行が残っていれば空 @test(parts_are_parts_of_the_whole) @test(rows_are_read_in_the_order_of_windows)
    #[must_use]
    pub fn reads(&self) -> Vec<Rect> {
        let (first, last) = self.columns;
        let mut reads = Vec::with_capacity(self.order.reads.len());
        for &y in &self.order.reads {
            reads.push(Rect { x: first, y, size: Size { width: last.wrapping_sub(first).wrapping_add(1), height: 1 } });
        }
        reads
    }

    /// [`Part::reads`] の初めの `read` 行だけで作り終える、出力の初めからの行の数。
    ///
    /// # 契約
    /// - 後: 読めていない行を使う初めの出力の行の番目 @test(sake::guests wicguestscale::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 行の数はどれでも
    #[must_use]
    pub fn completed(&self, read: usize) -> u32 {
        let mut rows = 0_u32;
        for placed in &self.order.placed {
            if placed.from.iter().any(|from| matches!(*from, order::Origin::Read(at) if at >= read)) {
                break;
            }
            rows = rows.saturating_add(1);
        }
        rows
    }

    /// 源の [`Part::reads`] の順の詰めた行 `read` と、残る行 `held` から、出力の画素を作る。
    ///
    /// # 契約
    /// - 前: `held` は [`Scaler::part`] に渡したもの @caller
    /// - 後: 答える形式で行ごとに詰めた画素。足りない源の画素は 0 とみなす。`held` は次の写しへ残る行になる @test(pictures_match_the_measured_rules) @test(parts_are_parts_of_the_whole) @test(kept_rows_show_the_old_pixels)
    /// - 変える: held
    ///
    /// 篩型で絞らない: 並びの長さはどの値でも (足りない所は 0)
    #[must_use]
    #[flux_rs::spec(fn(&Self, &mut Held, Vec<Vec<u8>>) -> Vec<u8>)]
    pub fn pixels(&self, held: &mut Held, read: Vec<Vec<u8>>) -> Vec<u8> {
        let scaler = self.scaler;
        let Rect { x, y, size } = self.shown;
        let (left, right) = self.columns;
        let before = held.rows();
        let read: Vec<Rc<[u8]>> = read.into_iter().map(Rc::from).collect();
        held.turned(&self.order, (x, size.width), y.wrapping_add(size.height), (&before, &read));
        let mut rows = Vec::with_capacity(before.len().saturating_add(read.len()));
        for line in before.iter().chain(&read) {
            rows.push(self.values(line, right.wrapping_sub(left).wrapping_add(1)));
        }
        let rows = Lines { rows: &rows, held: before.len(), left };
        let made = match &self.plan {
            Plan::Taken(across) => self.taken(&rows, across),
            Plan::Fixed(across, down, steep) => self.fixed(&rows, across, down, *steep),
            Plan::Float(across, down, lanes) => self.float(&rows, across, down, *lanes),
        };
        let answer = Row::new(scaler.out.to(), size.width);
        let mut out = Vec::new();
        for samples in &made {
            let mut row = vec![0; answer.bytes];
            scaler.out.row(size.width, &scaler.layout.write(samples), &mut row);
            out.extend_from_slice(&row);
        }
        out
    }

    /// 幅 `width` の源の行 `line` の、計算する形式の値。
    ///
    /// # 契約
    /// - 後: 値の並び @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 行はどのバイト列でも (足りない所は 0)
    fn values(&self, line: &[u8], width: u32) -> Vec<u16> {
        let scaler = self.scaler;
        let mut row = vec![0; Row::new(scaler.into.to(), width).bytes];
        scaler.into.row(width, line, &mut row);
        let mut samples = Vec::new();
        scaler.layout.read(&row, &mut samples);
        samples
    }

    /// 最近傍の行。
    ///
    /// # 契約
    /// - 後: 番目の画素をそのまま並べた行 @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 並びの長さはどの値でも (足りない所は 0)
    fn taken(&self, rows: &Lines<'_>, across: &[u32]) -> Vec<Vec<u16>> {
        let channels = self.scaler.layout.channels;
        let mut made = Vec::with_capacity(self.order.placed.len());
        for placed in &self.order.placed {
            let row = line(rows.rows, rows.at(placed, 0));
            let mut samples = Vec::with_capacity(across.len().wrapping_mul(channels));
            for &x in across {
                for channel in 0..channels {
                    samples.push(sample(row, x.wrapping_sub(rows.left), channels, channel));
                }
            }
            made.push(samples);
        }
        made
    }

    /// 線形と三次の行: 横も縦も切り捨てて 0 から 255 で止める。
    ///
    /// # 契約
    /// - 後: 横は重さの和 (線形は 256、三次は 65536 が 1)。縦は、三次なら半分に切り捨てた重さと値の積を一つずつ 8192 で切り捨てて足し、4 で割る @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 並びの長さはどの値でも (足りない所は 0)
    fn fixed(&self, rows: &Lines<'_>, across: &[[Tap<i32>; 4]], down: &[[Tap<i32>; 4]], steep: bool) -> Vec<Vec<u16>> {
        let channels = self.scaler.layout.channels;
        let shift = if steep { 16 } else { 8 };
        let mut middle = Vec::with_capacity(rows.rows.len());
        for row in rows.rows {
            let mut sums = Vec::with_capacity(across.len().wrapping_mul(channels));
            for taps in across {
                for channel in 0..channels {
                    let mut sum = 0_i32;
                    for tap in taps {
                        let value = i32::from(sample(row, tap.at.wrapping_sub(rows.left), channels, channel));
                        sum = sum.wrapping_add(tap.weight.wrapping_mul(value));
                    }
                    sums.push(byte(held(sum >> shift)));
                }
            }
            middle.push(sums);
        }
        let mut made = Vec::with_capacity(down.len());
        for (taps, placed) in down.iter().zip(&self.order.placed) {
            let mut samples = vec![0_i32; across.len().wrapping_mul(channels)];
            for (slot, tap) in taps.iter().enumerate() {
                let row = line(&middle, rows.at(placed, slot));
                for (sum, &value) in samples.iter_mut().zip(row) {
                    let value = i32::from(value);
                    let part = if steep { (tap.weight >> 1).wrapping_mul(value) >> 13 } else { tap.weight.wrapping_mul(value) };
                    *sum = sum.wrapping_add(part);
                }
            }
            let mut row = Vec::with_capacity(samples.len());
            for sum in samples {
                row.push(byte(held(if steep { sum >> 2 } else { sum >> 8 })));
            }
            made.push(row);
        }
        made
    }

    /// 面積の平均と高品質の三次の行: 横も縦も単精度で足し、終わりに一度だけ丸める。
    ///
    /// # 契約
    /// - 後: 横の和を縦の順に足して [`rounded`] で整数にした値 @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 並びの長さはどの値でも (足りない所は 0)
    fn float(&self, rows: &Lines<'_>, across: &[Vec<Tap<f32>>], down: &[Vec<Tap<f32>>], lanes: bool) -> Vec<Vec<u16>> {
        let Layout { channels, wide, .. } = self.scaler.layout;
        let top = if wide { u16::MAX } else { 255 };
        let mut middle = Vec::with_capacity(rows.rows.len());
        for row in rows.rows {
            let mut sums = Vec::with_capacity(across.len().wrapping_mul(channels));
            for taps in across {
                for channel in 0..channels {
                    sums.push(summed(taps, rows.left, row, channels, channel, lanes));
                }
            }
            middle.push(sums);
        }
        let mut made = Vec::with_capacity(down.len());
        for (taps, placed) in down.iter().zip(&self.order.placed) {
            let mut samples = vec![0.0_f32; across.len().wrapping_mul(channels)];
            for tap in taps {
                let row = line(&middle, rows.at(placed, index(tap.at.wrapping_sub(placed.first))));
                for (sum, &value) in samples.iter_mut().zip(row) {
                    *sum += tap.weight * value;
                }
            }
            let mut row = Vec::with_capacity(samples.len());
            for sum in samples {
                row.push(rounded(sum, top));
            }
            made.push(row);
        }
        made
    }
}

/// 詰めた一行のバイト数 (0 にはしない)。
struct Row {
    /// バイト数。
    bytes: usize,
}

impl Row {
    /// 幅 `width` の一行。
    ///
    /// # 契約
    /// - 後: `width` 画素を詰めたバイト数 @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    fn new(format: Format, width: u32) -> Row {
        // 幅は 2^24 までなので、一行は 2^27 バイトまで。
        let [a, b, c, d, ..] = format.row_bytes(width).to_le_bytes();
        Row { bytes: index(u32::from_le_bytes([a, b, c, d])).max(1) }
    }
}

/// `y` 番目の行。
///
/// # 契約
/// - 後: その行。無ければ空 @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 番目はどの値でも (外は空)
fn line<T>(rows: &[Vec<T>], y: usize) -> &[T] {
    rows.get(y).map(Vec::as_slice).absent(Absent::PastEnd, &[])
}

/// 0 から 255 の値の、下の 16 ビット。
///
/// # 契約
/// - 前: 0 から 65535
/// - 後: 同じ値 @kani(sums_are_held_to_bytes)
///
/// 篩型で絞らない: 下の 16 ビットだけを見る
const fn byte(value: i32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}
