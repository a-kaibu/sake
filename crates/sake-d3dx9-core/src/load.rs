//! D3DXLoadSurfaceFromMemory の画素の直し方: 形式の変換、色抜き、大きさの変え方、ディザ。
//!
//! 規則は、自作の面に読み込ませた Windows の d3dx9_35 の答えに合わせた (guest/d3dxload.golden)。
//!
//! 画素は A・R・G・B の単精度 (0 から 1) にして扱う。大きさを変える直し方は、軸ごとの「元の番と重み」の並び ([`kernel`]) で表し、
//! 二次元の重みは二つの軸の重みの積である。

use sake_geom::Size;
use sake_num::{Absent, Clamped as _, OrAbsent};
use sake_raster::single::{floor_i32, narrow, nearest_f32};

#[cfg(test)]
mod tests;

mod format;
mod filter;
mod kernel;
mod texels;

use format::*;
pub use format::{Format};
use filter::*;
pub use filter::{Filter, Kind, Precision, Refused, bias};
pub use kernel::{Axis, Taps, halved, kernel};
use texels::*;
pub use texels::{At, Cells, Colors, Image, Solid, load, load_colors, load_solid};

/// 段の数。`mips` が 0 なら `size` の長い辺が 1 になるまで。
///
/// # 契約
/// - 後: 上の通り @test(a_full_chain_ends_at_one_texel)
#[must_use]
pub const fn level_count(mips: u32, size: Size<u32>) -> u32 {
    if mips != 0 {
        return mips;
    }
    let longest = if size.width > size.height { size.width } else { size.height };
    u32::BITS.saturating_sub(longest.leading_zeros())
}

/// 輝度の赤・緑・青の重み。
const LUMINANCE: [f32; 3] = [0.2125, 0.7154, 0.0721];

/// ディザの並び。`DITHER[y % 4][x % 4]` に 1/2 を足して 16 で割った値を、切り捨ての前に足す。x と y は書く矩形の左上から数える。
const DITHER: [[u8; 4]; 4] = [[15, 7, 13, 5], [9, 1, 11, 3], [12, 4, 14, 6], [10, 2, 8, 0]];
