//! GetDIBits・SetDIBits の走査線と行の位置、装置のビットマップのバイト数。

use core::ops::Range;

use sake_geom::Size;
use sake_num::{Clamped, host_len};
use sake_raster::color::Quad;

use crate::mono::stride;
use crate::surface::Layout;

pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 画面の装置のビットマップの LOGBITMAP の形の語: 一面の 32 ビット。
pub const SCREEN_PLANES_BITS: u32 = crate::mono::SCREEN_BITS << 16 | 1;

/// 赤・緑・青の各 256 段の恒等の表の段の数。
const RAMP_STEPS: u32 = 3 * 256;

/// 転送の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// GetDIBits。
    Read,
    /// SetDIBits。
    Write,
}

/// 写すよう頼まれた走査線: 画像の高さ、始めの走査線、行の数。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 画像の高さ。
    pub height: u32,
    /// 始めの走査線。
    pub start: u32,
    /// 頼まれた行の数。
    pub lines: u32,
}

/// 実際に写す行数とバッファ内の行数。上から下の SetDIBits は、指定行数が残りの高さを超えてもバッファの最後の行から数える。
#[must_use]
pub fn transfer_rows(direction: Direction, buffer: Layout, Asked { height, start, lines }: Asked) -> (u32, u32) {
    let count = lines.min(height.saturating_sub(start));
    let rows = if direction == Direction::Write && buffer.top_down() { lines } else { count };
    (count, rows)
}

/// DIB の走査線の片側。
#[derive(Clone, Copy, Debug)]
pub struct Scanlines {
    /// 画素の先頭。
    pub bits: u32,
    /// 行の幅、形式と向き。
    pub layout: Layout,
    /// メモリに並ぶ行数。
    pub rows: u32,
    /// 最初に写す走査線の番号。
    pub start: u32,
}

impl Scanlines {
    /// 走査線 j のバイト位置。行の末尾の余白は位置の計算にだけ含める。上向きの並びなら j 行目、上から下の並びなら
    /// rows-1-j 行目の先頭。行の範囲外か、位置が収まらなければ `None`。
    #[must_use]
    pub fn row_offset(&self, j: u32) -> Option<u32> {
        let reversed = self.rows.checked_sub(j.checked_add(1)?)?;
        let index = if self.layout.top_down() { reversed } else { j };
        index.checked_mul(self.layout.stride())
    }

    /// 転送中の j 行目の番地。
    #[must_use]
    pub fn address(&self, j: u32) -> Option<u32> {
        self.start.checked_add(j).and_then(|line| self.row_offset(line)).and_then(|offset| self.bits.checked_add(offset))
    }
}

/// GetDIBits の 8 ビットの標準の色表の中ほどの `index` 番: 赤 3、緑 3、青 2 ビットの格子。
#[must_use]
pub const fn cube_quad(index: u8) -> Quad {
    Quad { red: index << 5, green: (index & 0x38) << 2, blue: index & 0xc0, reserved: 0 }
}

/// `count` 色の色表のバイト数。
#[must_use]
pub fn quad_bytes(count: u32) -> usize {
    host_len(count.saturating_mul(4))
}

/// `first` 番地から `len` バイトのホストの並びの範囲。
#[must_use]
pub fn piece(first: u32, len: usize) -> Range<usize> {
    let first = host_len(first);
    first..first.saturating_add(len)
}

/// 見出しの +12 の語 (面の数とビット数) のビット数。
#[must_use]
pub const fn bit_count(word: u32) -> u32 {
    word >> 16
}

/// 画面の装置のビットマップの画素のバイト数 (32 ビット、行は詰める)。
#[must_use]
pub const fn screen_bytes(size: Size<u32>) -> u32 {
    size.width.saturating_mul(4).saturating_mul(size.height)
}

/// 装置のビットマップの、32 ビットの画素 `pixels` 個のバイト数。
#[must_use]
pub const fn pixel_bytes(pixels: usize) -> usize {
    pixels.saturating_mul(4)
}

/// 白黒の装置のビットマップのバイト数。
#[must_use]
pub fn mono_bytes(size: Size<u32>) -> usize {
    host_len(stride(size.width).saturating_mul(size.height))
}

/// GetDeviceGammaRamp の表: 赤・緑・青の各 256 段の恒等の表 (段 i は i * 257)。
#[must_use]
pub fn gamma_ramp() -> Vec<u8> {
    (0..RAMP_STEPS).flat_map(|step| u16::clamped((step % 256).saturating_mul(257)).to_le_bytes()).collect()
}
