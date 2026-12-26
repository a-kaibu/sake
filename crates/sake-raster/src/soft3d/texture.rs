//! テクスチャの標本: 段の選び方、補間、端の扱い、カラーキー。
//!
//! 規則は Windows 実機の出力 (guest/d3d7text.golden・guest/d3d7level.golden・guest/d3d7lean.golden) で確かめる。

use crate::geom::Point;
use sake_num::Clamped;

use crate::pixels::{Masks, Widen};
use crate::surface::plane::{Format, Plane};

use super::level::{Cover, Ladder};
use super::output::entry_of;
use super::stage::Stage;
use super::vertex::Vertex;

/// 画素の赤・緑・青・アルファ (0 から 255)。
pub type Color = [u32; 4];

/// テクスチャの一つの段の画素。
pub struct Level<'a> {
    /// 段の画素のバイト。
    pub bytes: &'a [u8],
    /// 段の面の並び。
    pub plane: Plane,
}

/// 面の中の補間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Within {
    /// 最も近い一つの画素。
    Nearest,
    /// 隣の四つの画素を混ぜる。
    Linear,
}

/// 段の間の補間 (D3DTSS_MIPFILTER)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Between {
    /// 使う一番大きい段だけを使う。
    First,
    /// 深さの整数部の段。
    Nearest,
    /// 隣の二つの段を混ぜる。
    Linear,
}

/// 面の端の外の扱い (D3DTSS_ADDRESSU・D3DTSS_ADDRESSV)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// 繰り返す。
    Wrap,
    /// 一枚ごとに裏返して繰り返す。
    Mirror,
    /// 端の画素で止まる。
    Clamp,
    /// 縁の色 (0xAARRGGBB)。
    Border(u32),
}

/// 描くときのテクスチャ。
pub struct Texture<'a> {
    /// 大きい順の段。
    pub levels: Vec<Level<'a>>,
    /// 画素の形式。
    pub format: Format,
    /// 8 ビットの番号の面の、項目ごとの赤・緑・青。
    pub colors: &'a [[u8; 3]],
    /// 段 0 の演算。
    pub stage: Stage,
    /// 横と縦の端の扱い。
    pub address: [Address; 2],
    /// 拡大の補間。
    pub magnified: Within,
    /// 縮小の補間。
    pub reduced: Within,
    /// 段の間の補間。
    pub between: Between,
    /// 深さに足す段の数。
    pub bias: f32,
    /// 使う一番大きい段。
    pub least: u32,
    /// 頂点の rhw で遠近を付けるか (レンダーステート 4)。
    pub perspective: bool,
    /// 横と縦の座標を巻き付けるか (レンダーステート 128)。
    pub wound: [bool; 2],
    /// 透けさせる画素の生の値。
    pub key: Option<u32>,
}

/// RGB の面の生の値を、8 ビットのチャンネルとアルファへ広げる。
pub(super) fn expand(format: Format, raw: u32) -> Option<Color> {
    let ([red, green, blue], alpha) = match format {
        Format::Rgb555 => (Masks::RGB555.unpack(raw, Widen::Zero), 255),
        Format::Rgb565 => (Masks::RGB565.unpack(raw, Widen::Zero), 255),
        Format::Argb1555 => (Masks::RGB555.unpack(raw, Widen::Zero), if raw & 0x8000 == 0 { 0 } else { 255 }),
        Format::Argb4444 => {
            let [low, high, ..] = raw.to_le_bytes();
            ([high << 4, low & 0xf0, low << 4], u32::from(high >> 4).saturating_mul(17))
        }
        Format::Rgb32 | Format::Rgb24 => (Masks::RGB888.unpack(raw, Widen::Zero), 255),
        Format::Argb32 => (Masks::RGB888.unpack(raw, Widen::Zero), raw >> 24),
        Format::Indexed8 | Format::Raw(_) => return None,
    };
    Some([u32::from(red), u32::from(green), u32::from(blue), alpha])
}

/// 二つの色を `share` だけ混ぜる。
fn mixed(from: Color, to: Color, share: u32, (whole, bits): (u32, u32)) -> Color {
    let ([r0, g0, b0, a0], [r1, g1, b1, a1]) = (from, to);
    let rest = whole.saturating_sub(share);
    let mix = |a: u32, b: u32| a.saturating_mul(rest).saturating_add(b.saturating_mul(share)).wrapping_shr(bits);
    [mix(r0, r1), mix(g0, g1), mix(b0, b1), mix(a0, a1)]
}

/// 面の外へ出た画素の番号を、端の扱いで面の中へ移す。
pub(super) fn placed(address: Address, index: i64, size: i64) -> i64 {
    let last = size.wrapping_sub(1);
    match address {
        Address::Wrap => index & last,
        Address::Mirror => {
            if index & size == 0 {
                index & last
            } else {
                last.wrapping_sub(index & last)
            }
        }
        Address::Clamp | Address::Border(_) => index.clamp(0, last),
    }
}

/// 座標 `at` (2^16 を 1 とする) が面の外なら、縁の色。
const fn edged(address: Address, at: i64) -> Option<u32> {
    match address {
        Address::Border(color) if at < 0 || at >= 1 << 16 => Some(color),
        Address::Border(_) | Address::Wrap | Address::Mirror | Address::Clamp => None,
    }
}

/// 座標の一つの軸の、混ぜる二つの画素の番号と、後の画素の重み。
#[derive(Clone, Copy)]
struct Tap {
    index: i64,
    share: u32,
    /// 重みのビットの数。
    bits: u32,
}

/// 座標 `at` (2^16 を 1 とする) を、2^`log` 画素の軸の上の位置にする。
fn tapped(at: i64, log: u32, within: Within) -> Tap {
    let bits = 16u32.saturating_sub(log);
    let whole = 1i64.wrapping_shl(bits);
    let from = match within {
        Within::Nearest => at,
        Within::Linear => at.wrapping_sub(whole >> 1),
    };
    Tap { index: from.wrapping_shr(bits), share: u32::clamped(from & whole.wrapping_sub(1)), bits }
}

/// 座標 `at` を、始まりの頂点の座標 `from` の近くへ一回りだけ移す。
fn turned(from: f32, at: f32) -> f32 {
    let away = at - from;
    if away >= 0.5 {
        at - 1.0
    } else if away <= -0.5 {
        at + 1.0
    } else {
        at
    }
}

impl Texture<'_> {
    /// 三角形か線か点の頂点を、貼り方に合わせる。
    #[must_use]
    pub fn laid<const N: usize>(&self, vertices: [Vertex; N]) -> [Vertex; N] {
        let Some([u0, v0]) = vertices.first().map(|vertex| vertex.texture) else { return vertices };
        let [across, down] = self.wound;
        vertices.map(|vertex| {
            let [u, v] = vertex.texture;
            let texture = [if across { turned(u0, u) } else { u }, if down { turned(v0, v) } else { v }];
            Vertex { texture, rhw: if self.perspective { vertex.rhw } else { 1.0 }, ..vertex }
        })
    }

    /// 画素ごとに追うもの。
    #[must_use]
    pub fn cover(&self) -> Option<Cover> {
        if self.between == Between::First {
            return Some(Cover::Flat);
        }
        let plane = self.levels.first()?.plane;
        let side = |size: u32| Some(f32::from(u16::try_from(size).ok()?));
        let size = [side(plane.width())?, side(plane.height())?];
        Some(Cover::Laddered(Ladder { size, levels: i64::try_from(self.levels.len()).ok()?, bias: self.bias, least: i64::from(self.least) }))
    }

    /// 段 `level` の画素 `(x, y)` の色。
    fn texel(&self, level: &Level<'_>, x: i64, y: i64) -> Option<Color> {
        let [across, down] = self.address;
        let plane = level.plane;
        let (x, y) = (placed(across, x, i64::from(plane.width())), placed(down, y, i64::from(plane.height())));
        let raw = plane.get(level.bytes, Point { x: u32::try_from(x).ok()?, y: u32::try_from(y).ok()? })?;
        let [red, green, blue, alpha] = if self.format == Format::Indexed8 {
            let [red, green, blue] = *self.colors.get(usize::try_from(raw).ok()?)?;
            [u32::from(red), u32::from(green), u32::from(blue), 255]
        } else {
            expand(self.format, raw)?
        };
        Some([red, green, blue, if self.key == Some(raw) { 0 } else { alpha }])
    }

    /// 番号 `level` の段の、座標 `at` (2^16 を 1 とする) の色。
    fn tone(&self, level: i64, [u, v]: [i64; 2], within: Within) -> Option<Color> {
        let level = self.levels.get(usize::try_from(level).ok()?)?;
        let [wide, tall] = self.address;
        if let Some(border) = edged(wide, u).or_else(|| edged(tall, v)) {
            return expand(Format::Argb32, border);
        }
        let across = tapped(u, level.plane.width().trailing_zeros(), within);
        let down = tapped(v, level.plane.height().trailing_zeros(), within);
        let first = self.texel(level, across.index, down.index)?;
        if within == Within::Nearest {
            return Some(first);
        }
        let (right, below) = (across.index.wrapping_add(1), down.index.wrapping_add(1));
        let [second, third, fourth] = [self.texel(level, right, down.index)?, self.texel(level, across.index, below)?, self.texel(level, right, below)?];
        let row = (1u32.wrapping_shl(across.bits), across.bits);
        let column = (1u32.wrapping_shl(down.bits), down.bits);
        Some(mixed(mixed(first, second, across.share, row), mixed(third, fourth, across.share, row), down.share, column))
    }

    /// 座標 `place` (2^36 を 1 とする) の、段の深さ `depth` (2^11 を一段とする) の色。
    #[must_use]
    pub fn sample(&self, place: [i64; 2], depth: i64) -> Option<Color> {
        let at = place.map(|at| at >> 20);
        let last = i64::try_from(self.levels.len()).ok()?.wrapping_sub(1);
        let [first, end] = [i64::from(self.least).min(last), last].map(|level| level.wrapping_mul(1 << 11));
        let within = if depth < first { self.magnified } else { self.reduced };
        let depth = depth.clamp(first, end);
        let level = depth >> 11;
        match self.between {
            Between::First => self.tone(first >> 11, at, within),
            Between::Nearest => self.tone(level, at, within),
            Between::Linear => {
                let near = self.tone(level, at, within)?;
                let far = self.tone(level.wrapping_add(1).min(last), at, within)?;
                Some(mixed(near, far, u32::try_from(depth & 0x7ff).ok()?, (2047, 11)))
            }
        }
    }

    /// カラーキーで透ける画素か。`alpha` は標本のアルファ。
    #[must_use]
    pub(super) const fn pierced(&self, alpha: u32, at: [u32; 2]) -> bool {
        self.key.is_some() && alpha <= 15u32.saturating_sub(entry_of(at)).saturating_mul(16)
    }
}
