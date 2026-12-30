//! マウスの印の絵と画面の写しの計算。
//!
//! 実機 (guest/d3d8cursor.golden): 絵は一番近いテクセルで 32x32 に写し、アルファが 0xFF の画素だけが見える。

mod calls;
#[cfg(test)]
mod tests;

pub use self::calls::{Capture, CursorHandle, Fronted, GetFrontBuffer, Reclothe, Reveal, SetCursorPosition, SetCursorProperties, ShowCursor, Warp};

use sake_num::host_len;
use sake_raster::geom::Point;

/// 印の一辺の画素の数。
pub const SIDE: u32 = 32;
/// 一辺 `from` の絵の `at` 番の画素の、一辺 `to` の絵での番号。
///
/// # 契約
/// - 拒む: 積が 32 ビットに収まらないか、`to` が 0 なら `None`
/// - 後: 小さい方へ丸めた番号。`at` が絵の中なら答えも中 @test(sake::guests d3d8cursor::the_default_host_matches_windows) @test(sake_d3d9_core::d3d8::cursor::tests::a_spot_inside_stays_inside) @kani(d3d8_cursor_spots)
#[must_use]
pub(crate) const fn scaled(at: u32, to: u32, from: u32) -> Option<u32> {
    match at.checked_mul(to) {
        Some(product) => product.checked_div(from),
        None => None,
    }
}

/// 印の元の絵の大きさと、指す所。
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 指す所。
    pub hot: Point<u32>,
}

/// 32x32 に写した印の絵。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// 指す所。
    pub hot: Point<i32>,
    /// AND の面。見えない画素が 1 (行ごとに上の桁から)。
    pub and: Vec<u8>,
    /// 色 (0xAARRGGBB)。見えない画素は 0。
    pub colors: Vec<u32>,
}

impl Source {
    /// 絵の画素の並び `texels` (0xAARRGGBB) から作る印。
    ///
    /// # 契約
    /// - 拒む: 大きさが 2 の冪でないか、指す所が絵の外か、画素が足りなければ `None`
    /// - 後: 32x32 に写した印。アルファが 0xFF でない画素は、AND の面が 1 で色が 0 @test(sake_d3d9_core::d3d8::cursor::tests::only_opaque_texels_show) @test(sake::guests d3d8cursor::the_default_host_matches_windows)
    #[must_use]
    pub fn picture(self, texels: &[u32]) -> Option<Picture> {
        let Source { width, height, hot: Point { x, y } } = self;
        if !width.is_power_of_two() || !height.is_power_of_two() || x >= width || y >= height {
            return None;
        }
        let (mut colors, mut and) = (Vec::new(), Vec::new());
        for row in 0..SIDE {
            let mut line = 0u32;
            for column in 0..SIDE {
                let at = scaled(row, height, SIDE)?.checked_mul(width)?.checked_add(scaled(column, width, SIDE)?)?;
                let texel = *texels.get(host_len(at))?;
                let is_solid = texel >> 24 == 0xFF;
                colors.push(if is_solid { texel } else { 0 });
                line = line << 1 | u32::from(!is_solid);
            }
            and.extend(line.to_be_bytes());
        }
        let hot = Point { x: scaled(x, SIDE, width)?.cast_signed(), y: scaled(y, SIDE, height)?.cast_signed() };
        Some(Picture { hot, and, colors })
    }
}

/// 画面の画素 (BGRX、隙間なし) と幅。
#[derive(Clone, Copy, Debug)]
pub struct Screen<'a> {
    /// 画素。
    pub pixels: &'a [u8],
    /// 幅。
    pub width: u32,
}

/// 写し先の面の画素と行の幅。
#[derive(Debug)]
pub struct Copied<'a> {
    /// 画素。
    pub pixels: &'a mut [u8],
    /// 行の幅 (バイト)。
    pub pitch: u32,
    /// 全ての画素に置くアルファ。
    pub alpha: u8,
}

/// 画面 `from` の全体を、面 `into` の左上へ写す。
///
/// # 契約
/// - 後: 画面の中の画素は色が画面のもの、アルファが `into.alpha`。外の画素は変わらない @test(sake_d3d9_core::d3d8::cursor::tests::the_screen_lands_in_the_top_left) @test(sake::guests d3d8cursor::the_default_host_matches_windows)
pub fn show(from: Screen<'_>, into: Copied<'_>) {
    let Copied { pixels, pitch, alpha } = into;
    let rows = pixels.chunks_exact_mut(host_len(pitch).max(1)).zip(from.pixels.chunks_exact(host_len(from.width.saturating_mul(4)).max(1)));
    for (to, from) in rows {
        for ([blue, green, red, opacity], [b, g, r, _]) in to.as_chunks_mut::<4>().0.iter_mut().zip(from.as_chunks::<4>().0) {
            (*blue, *green, *red, *opacity) = (*b, *g, *r, alpha);
        }
    }
}
