//! 面の矩形を別の面の矩形へ写す (glBlitFramebuffer、guest/gl2blit.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::error::GlError;
use crate::frame::cells::largest;
use crate::frame::clear::Buffers;
use crate::frame::pen::writable;
use crate::frame::{Frame, Plane, indexed, planes};
use crate::number::{narrow, octet, truncated};
use crate::state::Groups;

/// GL_NEAREST。
const NEAREST: u32 = 0x2600;
/// GL_LINEAR。
const LINEAR: u32 = 0x2601;

/// 矩形の二つの隅。順が逆なら裏返る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Corners {
    /// 一つ目の隅の列。
    pub left: i32,
    /// 一つ目の隅の行。
    pub bottom: i32,
    /// 二つ目の隅の列。
    pub right: i32,
    /// 二つ目の隅の行。
    pub top: i32,
}

/// glBlitFramebuffer の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Blit {
    /// 読む矩形。
    pub from: Corners,
    /// 書く矩形。
    pub to: Corners,
    /// 写す面のビット。
    pub mask: u32,
    /// 拡大と縮小の仕方の語。
    pub filter: u32,
}

/// 読む面: 面と、色を読む所 (GL_NONE なら無し)。
#[derive(Clone, Copy, Debug)]
pub struct Read<'a> {
    /// 面。
    pub frame: &'a Frame,
    /// 色を読む所。
    pub color: Option<Plane>,
}

/// 軸一つの対応: 書く画素の番号から、読む画素の座標。
#[derive(Clone, Copy)]
struct Axis {
    from: [i32; 2],
    to: [i32; 2],
}

impl Axis {
    /// 書く画素 `at` の中心に当たる、読む座標。書く矩形の外は `None`。
    fn source(self, at: u32) -> Option<f64> {
        let [start, end] = self.to.map(f64::from);
        let [first, last] = self.from.map(f64::from);
        let center = f64::from(at) + 0.5;
        let part = (center - start) / (end - start);
        (0.0..1.0).contains(&part).then_some(first + part * (last - first))
    }
}

/// `size` 個の画素の中の、座標 `at` の画素。外は `None`。
fn inside(at: f64, size: u32) -> Option<u32> {
    (0.0..f64::from(size)).contains(&at).then_some(truncated(narrow(at.floor())).unsigned_abs())
}

/// 座標 `at` を挟む二つの画素と、二つ目の重み。端は端の画素。
fn around(at: f64, size: u32) -> [(u32, f64); 2] {
    let last = size.saturating_sub(1);
    let pixel = |center: f64| inside(center.clamp(0.0, f64::from(last)), size).absent(Absent::OutOfRange, 0);
    let low = (at - 0.5).floor();
    let weight = at - 0.5 - low;
    [(pixel(low), 1.0 - weight), (pixel(low + 1.0), weight)]
}

impl Blit {
    /// 読む矩形と書く矩形の、幅か高さが違うか (向きは問わない)。
    ///
    /// # 契約
    /// - 後: 裏返しただけなら偽 @test(sake::guests gl2msaa::the_default_host_matches_windows)
    #[must_use]
    pub fn is_scaled(&self) -> bool {
        let spans = |held: Corners| [held.left.abs_diff(held.right), held.bottom.abs_diff(held.top)];
        spans(self.from) != spans(self.to)
    }

    /// 引数を確かめた、写す面。
    ///
    /// # 契約
    /// - 拒む: 色と奥行きとステンシルの他のビットは [`GlError::InvalidValue`]、知らない仕方は [`GlError::InvalidEnum`]、奥行きか
    ///   ステンシルを GL_LINEAR で写すのは [`GlError::InvalidOperation`]
    /// - 後: ビットの立った面 @test(sake-gl frame::blit::tests::arguments_are_checked)
    pub fn planes(&self) -> Result<Buffers, GlError> {
        let chosen = Buffers::new(self.mask)?;
        if chosen.accum {
            return Err(GlError::InvalidValue);
        }
        match self.filter {
            LINEAR if chosen.depth || chosen.stencil => Err(GlError::InvalidOperation),
            NEAREST | LINEAR => Ok(chosen),
            _ => Err(GlError::InvalidEnum),
        }
    }

    /// 面 `read` の矩形を、状態 `groups` の描く面 `into` へ、面 `chosen` だけ写す。
    ///
    /// # 契約
    /// - 拒む: 番号の色の面と、奥行きの形式の違う面の奥行きかステンシルは [`GlError::InvalidOperation`]
    /// - 後: 書く矩形の、はさみの内側で、読む画素が面の中にある画素だけが変わる。書いてよい色の指定は掛からない
    ///   @test(sake-gl frame::blit::tests::pixels_follow_the_corners) @test(sake::guests gl2blit::the_default_host_matches_windows)
    pub fn run(&self, read: Read<'_>, into: &mut Frame, groups: &Groups, chosen: Buffers) -> Result<(), GlError> {
        let Read { frame, color } = read;
        if (chosen.depth || chosen.stencil) && frame.format.depth != into.format.depth || chosen.color && (indexed(frame.format) || indexed(into.format)) {
            return Err(GlError::InvalidOperation);
        }
        let bounds = writable(into, groups);
        let columns = Axis { from: [self.from.left, self.from.right], to: [self.to.left, self.to.right] };
        let rows = Axis { from: [self.from.bottom, self.from.top], to: [self.to.bottom, self.to.top] };
        let drawn = planes(into.format, groups.color.draw);
        for y in bounds.bottom..bounds.top {
            let Some(down) = rows.source(y) else { continue };
            for x in bounds.left..bounds.right {
                let Some(across) = columns.source(x) else { continue };
                let (Some(column), Some(row)) = (inside(across, frame.width), inside(down, frame.height)) else { continue };
                let (Some(from), Some(to)) = (frame.spot(column, row), into.spot(x, y)) else { continue };
                if let Some(plane) = color.filter(|_| chosen.color) {
                    let texel = if self.filter == LINEAR { mixed(frame, plane, [across, down]) } else { taken(frame, plane, from) };
                    put(into, drawn, to, texel);
                }
                if chosen.depth && let (Some(&value), Some(held)) = (frame.depth.get(from), into.depth.get_mut(to)) {
                    *held = value;
                }
                if chosen.stencil && let (Some(&value), Some(held)) = (frame.stencil.get(from), into.stencil.get_mut(to)) {
                    *held = value;
                }
            }
        }
        Ok(())
    }
}

/// 画素 `spot` の、0 から 1 の色とアルファ。
fn taken(frame: &Frame, plane: Plane, spot: usize) -> [f64; 4] {
    let channels = frame.channels();
    let raw = frame.pixels(plane).get(spot).copied().absent(Absent::PastEnd, 0);
    let ([red, green, blue], [red_bits, green_bits, blue_bits]) = (channels.unpack(raw), channels.bits());
    let unit = |value: u8, bits: u8| f64::from(value) / f64::from(largest(bits));
    [unit(red, red_bits), unit(green, green_bits), unit(blue, blue_bits), frame.alpha.get(spot).map(|&alpha| f64::from(alpha) / f64::from(u8::MAX)).absent(Absent::NotFound, 1.0)]
}

/// 座標 `at` を挟む四つの画素の、近さで混ぜた色。
fn mixed(frame: &Frame, plane: Plane, [across, down]: [f64; 2]) -> [f64; 4] {
    let mut sum = [0.0; 4];
    for (row, high) in around(down, frame.height) {
        for (column, wide) in around(across, frame.width) {
            let Some(spot) = frame.spot(column, row) else { continue };
            for (total, part) in sum.iter_mut().zip(taken(frame, plane, spot)) {
                *total += part * high * wide;
            }
        }
    }
    sum
}

/// 0 から 1 の値を、0 から `most` の整数に丸める。
fn scaled(value: f64, most: u8) -> u8 {
    octet(truncated(narrow(value * f64::from(most) + 0.5)).clamp(0, i32::from(most)).unsigned_abs())
}

/// 面 `into` の描く面 `drawn` の画素 `spot` を `color` にする。
fn put(into: &mut Frame, drawn: &[Plane], spot: usize, [red, green, blue, alpha]: [f64; 4]) {
    let channels = into.channels();
    let [red_bits, green_bits, blue_bits] = channels.bits();
        let raw = channels.pack([scaled(red, largest(red_bits)), scaled(green, largest(green_bits)), scaled(blue, largest(blue_bits))]);
    for &plane in drawn {
        if let Some(held) = into.pixels_mut(plane).get_mut(spot) {
            *held = raw;
        }
    }
    if let Some(held) = into.alpha.get_mut(spot) {
        *held = scaled(alpha, u8::MAX);
    }
}

#[cfg(test)]
mod tests;
