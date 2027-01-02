//! 画素から、ブロックに分ける成分の面を作る: 色の変換、端の複写、色差の間引き。

use sake_num::{Clamped, host_len};

use super::dct::{Block, forward};
use super::tables::Quantizer;
use super::{Header, Pixels};

/// ブロックの位置。
#[derive(Clone, Copy, Debug)]
pub(super) struct At {
    /// 左から何番目か。
    pub x: u32,
    /// 上から何番目か。
    pub y: u32,
}

/// 一つの成分の面。
pub(super) struct Component {
    /// 横のバイト数 (8 の倍数)。
    stride: usize,
    /// 絵が掛かるブロックの数 (横と縦)。
    blocks: [u32; 2],
    /// 8 の倍数の高さの画素。
    samples: Vec<u8>,
    /// 使う量子化の表。
    pub quantizer: Quantizer,
}

impl Component {
    /// SOF0 の標本化の比。
    pub fn sampling(&self, color: bool) -> u8 {
        if color && self.quantizer == Quantizer::Luma { 0x22 } else { 0x11 }
    }

    /// 横 `x`・縦 `y` 番目のブロックの量子化した係数。絵の掛からないブロックは、MCU の中で直前に書いたブロックの直流だけを持つ:
    /// 右にはみ出せば左のブロック、下にはみ出せば上の段の右端のブロック。
    pub fn coefficients(&self, At { x, y }: At) -> Block {
        let [across, down] = self.blocks;
        // はみ出すのは、MCU が横 2 ブロックの明るさだけ。
        let from = if y < down { x } else { x | 1 };
        let last = [from.min(across.saturating_sub(1)), y.min(down.saturating_sub(1))];
        let mut block = forward(&self.block(last), self.quantizer);
        if last != [x, y] {
            let [dc, ..] = block;
            block = [0; 64];
            let [first, ..] = &mut block;
            *first = dc;
        }
        block
    }

    fn block(&self, [x, y]: [u32; 2]) -> [u8; 64] {
        let mut block = [0; 64];
        let top = host_len(y).saturating_mul(8);
        let left = host_len(x).saturating_mul(8);
        for (line, row) in (top..).zip(block.as_chunks_mut::<8>().0) {
            let at = line.saturating_mul(self.stride).saturating_add(left);
            if let Some(from) = self.samples.get(at..at.saturating_add(8)) {
                row.copy_from_slice(from);
            }
        }
        block
    }
}

/// 固定小数点 16 ビットの係数を掛けて足し、下の 16 ビットを落とす。
fn weigh(terms: [(i32, u8); 3], add: i32) -> u8 {
    let sum = terms.into_iter().fold(add, |sum, (factor, value)| sum.saturating_add(factor.saturating_mul(i32::from(value))));
    u8::clamped(sum.max(0) >> 16)
}

/// 青・緑・赤の画素を Y・Cb・Cr にする (IJG と同じ丸め)。
fn converted([blue, green, red]: [u8; 3]) -> [u8; 3] {
    // 色差の中心 128 と、丸めに足す半分より 1 小さい値。
    let chroma = 0x0080_7fff;
    [
        weigh([(19595, red), (38470, green), (7471, blue)], 1 << 15),
        weigh([(-11059, red), (-21709, green), (32768, blue)], chroma),
        weigh([(32768, red), (-27439, green), (-5329, blue)], chroma),
    ]
}

/// `width` x `height` の面を、右の列と下の行を複写して `stride` x `lines` にする。
fn widened(plane: impl Iterator<Item = u8>, width: usize, stride: usize, lines: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(stride.saturating_mul(lines));
    let mut row = Vec::with_capacity(stride);
    for value in plane {
        row.push(value);
        if row.len() == width {
            row.resize(stride, value);
            out.append(&mut row);
        }
    }
    deepened(out, stride, lines)
}

/// 下の行を複写して、`stride` バイトの `lines` 行にする。
fn deepened(mut plane: Vec<u8>, stride: usize, lines: usize) -> Vec<u8> {
    let last = plane.len().saturating_sub(stride);
    while plane.len() < stride.saturating_mul(lines) {
        plane.extend_from_within(last..last.saturating_add(stride));
    }
    plane
}

/// 2x2 を一つにする。丸めに足す値は左から 1・2 を繰り返す。
fn halved(full: &[u8], stride: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(full.len() / 4);
    for pair in full.chunks_exact(stride.saturating_mul(2)) {
        let (above, below) = pair.split_at(stride.min(pair.len()));
        let (above, _) = above.as_chunks::<2>();
        let (below, _) = below.as_chunks::<2>();
        for ((&[a, b], &[c, d]), bias) in above.iter().zip(below).zip([1_u16, 2].into_iter().cycle()) {
            let sum = [a, b, c, d].into_iter().fold(bias, |sum, value| sum.saturating_add(u16::from(value)));
            out.push(u8::clamped(sum >> 2));
        }
    }
    out
}

/// 灰色は一つ、色は Y・Cb・Cr の三つの面。
pub(super) fn components(header: &Header, rows: &[u8]) -> Vec<Component> {
    let (width, height) = (host_len(header.width), host_len(header.height));
    let blocks = [header.width.div_ceil(8), header.height.div_ceil(8)];
    let padded = |side: u32, to: u32| host_len(side.div_ceil(to).saturating_mul(to));
    let plane = |samples, stride, blocks, quantizer| Component { stride, blocks, samples, quantizer };
    match header.pixels {
        Pixels::Gray => {
            let stride = padded(header.width, 8);
            let samples = widened(rows.iter().copied(), width, stride, padded(header.height, 8));
            vec![plane(samples, stride, blocks, Quantizer::Luma)]
        }
        Pixels::Bgr => {
            let (pixels, _) = rows.as_chunks::<3>();
            let (stride, lines) = (padded(header.width, 16), padded(header.height, 16));
            // 色差の下の端は、間引いた後の行を複写する。
            let even = padded(header.height, 2);
            let half = [header.width.div_ceil(2).div_ceil(8), header.height.div_ceil(2).div_ceil(8)];
            let channel = |index: usize| {
                let values = pixels.iter().take(width.saturating_mul(height)).map(move |&pixel| {
                    let [y, cb, cr] = converted(pixel);
                    match index {
                        0 => y,
                        1 => cb,
                        _ => cr,
                    }
                });
                widened(values, width, stride, if index == 0 { lines } else { even })
            };
            let chroma = |index| deepened(halved(&channel(index), stride), stride / 2, lines / 2);
            vec![
                plane(channel(0), stride, blocks, Quantizer::Luma),
                plane(chroma(1), stride / 2, half, Quantizer::Chroma),
                plane(chroma(2), stride / 2, half, Quantizer::Chroma),
            ]
        }
    }
}
