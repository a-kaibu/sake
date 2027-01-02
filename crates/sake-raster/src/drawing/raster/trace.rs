//! Direct3D 9 の線の画素。光らせる画素と面の端の切り方は [`crate::fixed3d::line`] の規則。
//!
//! CI の Windows の描画装置 (guest/d3d9line.golden): 色は切って 1/256 画素へ置いた両端の間で長い向きだけに単精度で補間し、最も近い整数
//! (二つあれば偶数) へ丸める。LASTPIXEL は画素を変えず、続く線は線を一本ずつ描いた画素になる。

use sake_save::Save;

use super::{Canvas, Channels, Corner, nearest_byte, shares};
use crate::fixed3d::clip::along;
use crate::fixed3d::cover;
use crate::fixed3d::line::{Line, clipped};
use crate::geom::{Point, Size};

/// 面の中へ切った線。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Trace {
    /// 両端の 1/256 画素の位置。
    ends: [Point<i32>; 2],
    /// 両端の色 (1 が全て)。
    colors: [Channels<f32>; 2],
}

impl Trace {
    /// 頂点 `from` から `to` への線の、大きさ `size` の面の中の部分。
    ///
    /// # 契約
    /// - 拒む: 両端が同じ 1/256 画素の位置か、面に掛からなければ `None`
    /// - 後: 切った両端と、その割合の色 @test(the_traced_pixels_are_the_measured_ones) @test(sake::guests d3d9line::the_default_host_matches_windows)
    #[must_use]
    pub fn new(from: &Corner, to: &Corner, Size { width, height }: Size<u16>) -> Option<Self> {
        let size = [width, height].map(f32::from);
        let [columns, rows] = size;
        let ends = [from, to].map(|corner| places([corner.x, corner.y]));
        let [Some(start), Some(end)] = ends else { return None };
        if start == end {
            return None;
        }
        let leaves = [from, to].map(|Corner { place: [x, y], .. }| *x < 0.0 || *y < 0.0 || *x > columns || *y > rows);
        let [(first, near), (last, far)] = clipped([start, end], size, leaves)?;
        let (one, two) = (shares(from.color), shares(to.color));
        let at = |t: f32| {
            let mut made = one;
            if t == 1.0 {
                made = two;
            } else if t != 0.0 {
                for (made, two) in made.iter_mut().zip(two) {
                    *made = along(*made, two, t);
                }
            }
            made
        };
        Some(Trace { ends: [first, last], colors: [at(near), at(far)] })
    }
}

/// 1/256 画素の位置の、画素の単位の位置。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 256 で割った値 @test(the_traced_pixels_are_the_measured_ones)
fn places(at: [i64; 2]) -> Option<[f32; 2]> {
    let [x, y] = at.map(|at| i32::try_from(at).ok());
    Some(cover::places(Point { x: x?, y: y? }))
}

impl Canvas<'_> {
    /// 線 `trace` の光らせる画素を塗る。
    ///
    /// # 契約
    /// - 後: 光らせる画素が、長い向きに補間した画素の中心の色。アルファの無い面の X のバイトは 0 @test(the_traced_pixels_are_the_measured_ones) @test(sake::guests d3d9line::the_default_host_matches_windows)
    pub(in crate::drawing) fn trace(&mut self, Trace { ends: [from, to], colors: [one, two] }: &Trace) {
        let Some(line) = Line::new(*from, *to) else { return };
        let tall = to.y.abs_diff(from.y) > to.x.abs_diff(from.x);
        let [start, end] = [*from, *to].map(|end| {
            let [x, y] = cover::places(end);
            (if tall { y } else { x }) + 0.5
        });
        let scale = 1.0 / (end - start);
        let [columns, rows] = line.reach(self.width, self.height);
        let stride = usize::from(self.width).max(1);
        for (pixels, y) in self.pixels.chunks_mut(stride).zip(0..self.height).skip(usize::from(rows.start)).take(rows.len()) {
            for (pixel, x) in pixels.iter_mut().zip(0..self.width).skip(usize::from(columns.start)).take(columns.len()) {
                if !line.lights(x, y) {
                    continue;
                }
                let center = f32::from(if tall { y } else { x }) + 0.5;
                let mut made = [0; 4];
                for ((made, one), two) in made.iter_mut().zip(one).zip(two) {
                    let slope = (two - one) * scale;
                    *made = nearest_byte((one - slope * start) + slope * center);
                }
                let [blue, green, red, alpha] = made;
                *pixel = [blue, green, red, if self.alpha { alpha } else { 0 }];
            }
        }
    }
}

#[cfg(test)]
mod tests;
