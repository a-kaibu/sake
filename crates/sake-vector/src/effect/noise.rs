//! Turbulence エフェクトのノイズ (guest/d2dnoise.golden)。SVG の feTurbulence の参照の手順と同じで、
//! 画素の位置 (x, y) の値を、掛けた透けにしてバイトにする。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::blend::byte;
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;
use crate::real::Real;
use sake_geom::Point;

#[cfg(test)]
mod tests;

/// 格子の大きさ。
const CELLS: usize = 256;
/// 格子の表の長さ (端の先を引けるように二周分と二つ)。
const LENGTH: usize = 2 * CELLS + 2;
/// 乱数の法。
const MODULUS: u64 = 2_147_483_647;
/// 乱数の種の上限。大きい種はこの値になる。
const LARGEST_SEED: u32 = 10_000;
/// 描くノイズの一辺の上限 (画素)。
const FAR: u32 = 4096;

/// Turbulence の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turbulence {
    /// 描く範囲の左上の画素。
    pub origin: [u32; 2],
    /// 描く範囲の幅と高さ。0 は指定していない。
    pub size: [u32; 2],
    /// 横と縦の基本の周波数。
    pub frequency: [Real; 2],
    /// 重ねる回数。
    pub octaves: u32,
    /// 乱数の種。10000 より大きい種は 10000 と同じ。
    pub seed: u32,
    /// 和の絶対値を重ねる (偽なら和をそのまま重ねる)。
    pub folded: bool,
    /// 端がつながるようにする。
    pub stitched: bool,
}

/// 一つの格子点の傾き。
type Slope = [Real; 2];

/// 種から作る格子の並びと、色ごとの傾き。
struct Lattice {
    order: Vec<usize>,
    slopes: [Vec<Slope>; 4],
}

/// 乱数の次の値。
const fn following(state: u64) -> u64 {
    state.wrapping_mul(16807) % MODULUS
}

impl Lattice {
    fn of(seed: u32) -> Lattice {
        // 0 の種は 1 と同じで、大きい種は上限になる。
        let mut state = u64::from(seed.clamp(1, LARGEST_SEED));
        let slopes = [(); 4].map(|()| {
            let mut slopes = Vec::with_capacity(LENGTH);
            for _ in 0..CELLS {
                let raw = [(); 2].map(|()| {
                    state = following(state);
                    let [low, high, ..] = (state % 512).to_le_bytes();
                    Real::from_int(i32::from(u16::from_le_bytes([low, high])).wrapping_sub(256)) * Real::of(1.0 / 256.0)
                });
                slopes.push(unit(raw));
            }
            slopes
        });
        let mut order: Vec<usize> = (0..CELLS).collect();
        for index in (1..CELLS).rev() {
            state = following(state);
            // 256 で割った余りは一番下のバイト。
            let [other, ..] = state.to_le_bytes();
            order.swap(index, usize::from(other));
        }
        let around = |at: usize| at % CELLS;
        let slopes = slopes.map(|held| (0..LENGTH).map(|at| held.get(around(at)).copied().absent(Absent::PastEnd, [Real::ZERO; 2])).collect());
        let order = (0..LENGTH).map(|at| order.get(around(at)).copied().absent(Absent::PastEnd, 0)).collect();
        Lattice { order, slopes }
    }

    fn order(&self, at: usize) -> usize {
        self.order.get(at).copied().absent(Absent::PastEnd, 0)
    }

    /// 色 `channel` のノイズの、格子の上の位置 `at` の値。`wrap` があれば、その幅で格子を折り返す。
    fn noise(&self, channel: usize, at: [Real; 2], wrap: Option<[i32; 2]>) -> Real {
        let cells = at.map(Real::floored);
        let [x0, y0] = cells;
        let [rx0, ry0] = [at[0] - Real::from_int(x0), at[1] - Real::from_int(y0)];
        let [rx1, ry1] = [rx0 - Real::ONE, ry0 - Real::ONE];
        let folded = |cell: i32, axis: usize| {
            let held = match wrap.and_then(|wrap| wrap.get(axis).copied()) {
                Some(width) if cell >= width => cell.wrapping_sub(width),
                Some(_) | None => cell,
            };
            let [low, ..] = held.to_le_bytes();
            usize::from(low)
        };
        let [left, right] = [x0, x0.wrapping_add(1)].map(|cell| self.order(folded(cell, 0)));
        let [top, bottom] = [y0, y0.wrapping_add(1)].map(|cell| folded(cell, 1));
        let toward = |cell: usize, [x, y]: Slope| {
            let [across, down] = self.slopes.get(channel).and_then(|slopes| slopes.get(cell)).copied().absent(Absent::PastEnd, [Real::ZERO; 2]);
            x * across + y * down
        };
        let curve = |t: Real| t * t * (Real::of(3.0) - Real::of(2.0) * t);
        let between = |share: Real, from: Real, to: Real| from + share * (to - from);
        let across = curve(rx0);
        let upper = between(across, toward(self.order(left.wrapping_add(top)), [rx0, ry0]), toward(self.order(right.wrapping_add(top)), [rx1, ry0]));
        let lower = between(across, toward(self.order(left.wrapping_add(bottom)), [rx0, ry1]), toward(self.order(right.wrapping_add(bottom)), [rx1, ry1]));
        between(curve(ry0), upper, lower)
    }
}

/// 長さ 1 にした傾き。0 はそのまま。
fn unit([x, y]: Slope) -> Slope {
    let length = (x * x + y * y).root();
    if length.is_zero() {
        return [x, y];
    }
    [x / length, y / length]
}

impl Turbulence {
    /// 作ったときの値。大きさは指定していない。
    pub const DEFAULT: Turbulence = Turbulence { origin: [0; 2], size: [0; 2], frequency: [Real::of(0.01); 2], octaves: 1, seed: 0, folded: false, stitched: false };

    /// 測った値の組か。
    fn measured(self) -> bool {
        let dyadic = self.frequency.iter().all(|held| [0.125, 0.25, 0.5].iter().any(|measured| held.equals(Real::of(*measured))));
        let sized = self.size.iter().all(|side| (1..=FAR).contains(side)) && self.origin.iter().all(|at| *at <= FAR);
        dyadic && sized && (1..=4).contains(&self.octaves) && (!self.stitched || (self.origin == [0; 2] && self.tile().is_some()))
    }

    /// 端がつながる範囲の、横と縦の格子の数。割り切れなければ `None`。
    fn tile(self) -> Option<[i32; 2]> {
        let side = |size: u32, frequency: Real| {
            let cells = Real::from_int(size.cast_signed()) * frequency;
            let whole = cells.floored();
            Real::from_int(whole).equals(cells).then_some(whole)
        };
        let [[width, height], [across, down]] = [self.size, self.frequency.map(Real::bits)];
        Some([side(width, Real::from_bits(across))?, side(height, Real::from_bits(down))?])
    }

    /// 画素 `at` の掛けた透けの BGRA。
    fn pixel(self, lattice: &Lattice, tile: Option<[i32; 2]>, at: [u32; 2]) -> [u8; 4] {
        let [red, green, blue, alpha] = [0, 1, 2, 3].map(|channel| {
            let mut place = [0, 1].map(|axis| {
                let [held, frequency] = [at.get(axis).copied().absent(Absent::PastEnd, 0), self.frequency.get(axis).copied().absent(Absent::PastEnd, Real::ZERO).bits()];
                Real::from_int(held.cast_signed()) * Real::from_bits(frequency)
            });
            let mut wrap = tile;
            let mut share = Real::ONE;
            let mut sum = Real::ZERO;
            for _ in 0..self.octaves {
                let held = lattice.noise(channel, place, wrap);
                sum = sum + if self.folded { held.abs() } else { held } * share;
                place = place.map(|at| at + at);
                share = share * Real::HALF;
                wrap = wrap.map(|wrap| wrap.map(|width| width.wrapping_mul(2)));
            }
            let held = if self.folded { sum } else { (sum + Real::ONE) * Real::HALF };
            held.larger(Real::ZERO).smaller(Real::ONE)
        });
        [byte(blue * alpha), byte(green * alpha), byte(red * alpha), byte(alpha)]
    }

    /// 描く範囲の画と、その左上の位置。測っていない値の組なら `None`。
    ///
    /// # 契約
    /// - 後: 大きさが `size` の BGRA の掛けた透けの画で、10000 より大きい種は 10000 と同じ @test(sake_vector::effect::noise::tests::large_seeds_are_clamped) @test(sake_vector::effect::noise::tests::only_measured_values_are_drawn) @test(sake::guests d2dnoise::the_default_host_matches_windows)
    #[must_use]
    pub fn laid(self) -> Option<(Image, [i32; 2])> {
        self.measured().then_some(())?;
        let mut made = Image::new(self.size, Format { code: BGRA, alpha: PREMULTIPLIED })?;
        let lattice = Lattice::of(self.seed);
        let tile = if self.stitched { self.tile() } else { None };
        let [[left, top], [width, height]] = [self.origin, self.size];
        for y in 0..height {
            for x in 0..width {
                made.paint(Point { x, y }, self.pixel(&lattice, tile, [left.wrapping_add(x), top.wrapping_add(y)]));
            }
        }
        Some((made, self.origin.map(u32::cast_signed)))
    }
}
