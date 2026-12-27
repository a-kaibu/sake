//! アルファとキーの転送の画素の計算 (AlphaBlend・TransparentBlt と、その gdi32 の版)。
//!
//! 全て Windows 実機 (guest/msimg.golden・guest/gdiblend.golden・guest/gditrans.golden) で測った。
//! - 大きさが違えば、転送先の画素の真ん中に最も近い転送元の画素を選ぶ。
//! - 32 ビットの画素は上の 8 ビットも混ぜる。24 ビットと 16 ビットの画素は 8 ビットへ広げて混ぜ、書くときに切り捨てる。

mod drawing;

pub use drawing::Blended;

use crate::surface::{Depth, from_raw, to_raw};
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_raster::color::Rgb;
use sake_raster::gdi::region::Area;

/// 転送先と転送元の大きさの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sizes {
    /// 負の大きさがある。
    Negative,
    /// 負の大きさは無く、0 がある。
    Empty,
    /// 全て正。
    Full,
}

/// 頼まれた転送の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extents {
    /// 転送先の大きさ。
    pub target: Size<i32>,
    /// 転送元の大きさ。
    pub source: Size<i32>,
}

impl Extents {
    /// どれかが負なら `Negative`、負が無くて 0 があれば `Empty`、全て正なら `Full`。
    #[must_use]
    pub const fn sizes(self) -> Sizes {
        let (a, b, c, d) = (self.target.width, self.target.height, self.source.width, self.source.height);
        if a < 0 || b < 0 || c < 0 || d < 0 {
            Sizes::Negative
        } else if a == 0 || b == 0 || c == 0 || d == 0 {
            Sizes::Empty
        } else {
            Sizes::Full
        }
    }
}

/// `(value * scale + 127) / 255`。
fn scaled(value: u8, scale: u8) -> u32 {
    u32::from(value).wrapping_mul(u32::from(scale)).wrapping_add(127) / 255
}

/// 値の下の 8 ビット。
const fn low(value: u32) -> u8 {
    let [byte, ..] = value.to_le_bytes();
    byte
}

/// 定数のアルファ `constant` で混ぜた一つのチャンネル: `(source * c + target * (255 - c) + 127) / 255`。
fn faded(source: u8, target: u8, constant: u8) -> u8 {
    let mixed = u32::from(source).wrapping_mul(u32::from(constant)).wrapping_add(u32::from(target).wrapping_mul(u32::from(!constant)));
    low(mixed.wrapping_add(127) / 255)
}

/// 画素ごとのアルファ (AC_SRC_ALPHA) で混ぜた画素 (青・緑・赤・上の 8 ビット)。転送元を定数で縮めてから、チャンネルごとに
/// 転送元 + 縮めた転送先 (和の下の 8 ビット)。縮めたアルファが 0 なら転送先のまま。
fn covered(source: [u8; 4], target: [u8; 4], constant: u8) -> [u8; 4] {
    let [.., alpha] = source;
    let alpha = low(scaled(alpha, constant));
    if alpha == 0 {
        return target;
    }
    let mut out = target;
    for (slot, value) in out.iter_mut().zip(source) {
        *slot = low(scaled(value, constant).wrapping_add(scaled(*slot, !alpha)));
    }
    out
}

/// 転送元と転送先の一画素 (青・緑・赤・上の 8 ビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    /// 転送元の画素。
    pub source: [u8; 4],
    /// 転送先の画素。
    pub target: [u8; 4],
}

/// 転送元と転送先の画素の合わせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formula {
    /// 転送元の画素のアルファと、一定のアルファで重ねる。
    Covered(u8),
    /// 一定のアルファだけで混ぜる。
    Faded(u8),
    /// この青・緑・赤でない画素だけを、上の 8 ビットを 0 にして写す。
    Except([u8; 3]),
}

impl Formula {
    /// 転送先に書く画素。元の値のままなら `None`。
    #[must_use]
    pub fn mixed(self, cells: Cells) -> Option<[u8; 4]> {
        let Cells { source, target } = cells;
        match self {
            Self::Covered(constant) => Some(covered(source, target, constant)),
            Self::Faded(constant) => {
                let mut out = target;
                for (slot, value) in out.iter_mut().zip(source) {
                    *slot = faded(value, *slot, constant);
                }
                Some(out)
            }
            Self::Except(key) => {
                let [blue, green, red, _] = source;
                if [blue, green, red] == key { None } else { Some([blue, green, red, 0]) }
            }
        }
    }
}

/// 形式 `depth` の生の値の、青・緑・赤・上の 8 ビット (上の 8 ビットの無い形式は 0xFF)。色表の形式は `None`。
#[must_use]
pub fn channels(raw: u32, depth: Depth) -> Option<[u8; 4]> {
    if depth == Depth::Rgb32 {
        return Some(raw.to_le_bytes());
    }
    let color = from_raw(raw, depth, &[])?;
    Some([color.blue, color.green, color.red, 0xFF])
}

/// 青・緑・赤・上の 8 ビットの並びの画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bgra(pub [u8; 4]);

/// 画素の、形式 `depth` の生の値。色表の形式は `None`。
#[must_use]
pub fn packed(Bgra([blue, green, red, top]): Bgra, depth: Depth) -> Option<u32> {
    if depth == Depth::Rgb32 {
        return Some(u32::from_le_bytes([blue, green, red, top]));
    }
    to_raw(Rgb { red, green, blue }, depth, &[])
}

/// 転送先の矩形の `at` 番目 (幅か高さ `wide`) に写る、転送元 (幅か高さ `from`) の番号: 画素の真ん中に最も近い
/// `(2 * at + 1) * from / (2 * wide)`。
fn nearest_index(at: u32, wide: u32, from: u32) -> u64 {
    let middle = u64::from(at).wrapping_mul(2).wrapping_add(1).wrapping_mul(u64::from(from));
    middle.checked_div(u64::from(wide).wrapping_mul(2)).absent(Absent::DividedByZero, 0)
}

/// 転送元の画素の並びから、転送先の画素ごとに選ぶ写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    /// 転送先の矩形。
    pub area: Area,
    /// 転送元の矩形の大きさ。
    pub source: Size<u32>,
}

impl Sample {
    /// 転送先の画素 `at` に写る、転送元の矩形を上の行から並べた中の番号。`at` が矩形の左上より前か、矩形が 32 ビットに
    /// 収まらなければ `None`。
    #[must_use]
    pub fn index(&self, at: Point<i64>) -> Option<usize> {
        let count = |value: i64| u32::try_from(value).ok();
        let (width, height) = (count(self.area.right.wrapping_sub(self.area.left))?, count(self.area.bottom.wrapping_sub(self.area.top))?);
        let column = nearest_index(count(at.x.wrapping_sub(self.area.left))?, width, self.source.width);
        let row = nearest_index(count(at.y.wrapping_sub(self.area.top))?, height, self.source.height);
        usize::try_from(row.wrapping_mul(u64::from(self.source.width)).wrapping_add(column)).ok()
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
