//! 画素から、ブロックに分ける成分の面を作る: 色の変換、端の複写、色差の間引き。

use sake_num::{Absent, Clamped, OrAbsent as _, host_len};

use super::dct::{Block, forward};
use super::tables::Quantizer;
use super::{Header, Pixels, Quality};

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
    /// MCU の中のブロックの数 (横と縦)。
    pub factors: [u32; 2],
    /// 量子化の表の値 (行の順)。
    steps: [u8; 64],
}

impl Component {
    /// 横のバイト数 `stride` と絵の掛かるブロック `blocks` を持つ面。
    fn new((stride, blocks): (usize, [u32; 2]), samples: Vec<u8>, (quantizer, factors): (Quantizer, [u32; 2]), quality: Quality) -> Self {
        Component { stride, blocks, samples, quantizer, factors, steps: quantizer.steps(quality) }
    }

    /// SOF0 の標本化の比。
    pub fn sampling(&self) -> u8 {
        let [across, down] = self.factors;
        u8::clamped(across.saturating_mul(16).saturating_add(down))
    }

    /// 横 `x`・縦 `y` 番目のブロックの量子化した係数。絵の掛からないブロックは、MCU の中で直前に書いたブロックの直流だけを持つ:
    /// 右にはみ出せば左のブロック、下にはみ出せば上の段の右端のブロック。
    pub fn coefficients(&self, At { x, y }: At) -> Block {
        let [across, down] = self.blocks;
        let [wide, _] = self.factors;
        // 下にはみ出した段は、上の段の MCU の右端を写す。
        let end = x.checked_rem(wide).absent(Absent::Unset, 0);
        let from = if y < down { x } else { x.saturating_sub(end).saturating_add(wide.saturating_sub(1)) };
        let last = [from.min(across.saturating_sub(1)), y.min(down.saturating_sub(1))];
        let mut block = forward(&self.block(last), &self.steps);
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

/// `across` × `down` の画素を一つにする (横も縦も 1 か 2)。丸めに足す値は IJG と同じ: 縦横半分は左から 1・2、横半分は 0・1、縦半分は 1。
fn reduced(full: &[u8], stride: usize, [across, down]: [u32; 2]) -> Vec<u8> {
    let biases: [u16; 2] = match (across, down) {
        (2, 2) => [1, 2],
        (2, 1) => [0, 1],
        (1, 2) => [1, 1],
        _ => return full.to_vec(),
    };
    let (across, down) = (host_len(across), host_len(down));
    let shift = across.saturating_mul(down).trailing_zeros();
    let mut out = Vec::with_capacity(full.len() >> shift);
    for band in full.chunks_exact(stride.saturating_mul(down)) {
        let mut sums: Vec<u16> = biases.into_iter().cycle().take(stride >> across.trailing_zeros()).collect();
        for row in band.chunks_exact(stride) {
            for (sum, group) in sums.iter_mut().zip(row.chunks_exact(across)) {
                *sum = group.iter().fold(*sum, |sum, &value| sum.saturating_add(u16::from(value)));
            }
        }
        out.extend(sums.into_iter().map(|sum| u8::clamped(sum >> shift)));
    }
    out
}

/// YCCK の色の成分にする青・緑・赤。Windows は CMYK の値を全て 255 から引いて libjpeg に渡し、libjpeg はシアン・マゼンタ・
/// 黄をもう一度引いて色にするので、元の値がそのまま赤・緑・青になり、黒だけが反転して残る。
const fn tints([cyan, magenta, yellow, _]: [u8; 4]) -> [u8; 3] {
    [yellow, magenta, cyan]
}

/// 色の絵の大きさと色差の間引き。
#[derive(Clone, Copy)]
struct Frame {
    width: u32,
    height: u32,
    factors: [u32; 2],
    quality: Quality,
}

impl Frame {
    fn padded(side: u32, to: u32) -> usize {
        host_len(side.div_ceil(to).saturating_mul(to))
    }

    /// 間引かない面の横のバイト数。
    fn stride(self) -> usize {
        let [across, _] = self.factors;
        Frame::padded(self.width, across.saturating_mul(8))
    }

    /// 明るさと同じ細かさの面。`values` は絵の画素の順の値。
    fn full(self, values: impl Iterator<Item = u8>) -> Component {
        let [_, down] = self.factors;
        let stride = self.stride();
        let samples = widened(values, host_len(self.width), stride, Frame::padded(self.height, down.saturating_mul(8)));
        let blocks = [self.width.div_ceil(8), self.height.div_ceil(8)];
        Component::new((stride, blocks), samples, (Quantizer::Luma, self.factors), self.quality)
    }

    /// 間引いた色差の面。
    fn chroma(self, values: impl Iterator<Item = u8>) -> Component {
        let [across, down] = self.factors;
        let stride = self.stride();
        // 色差の下の端は、間引いた後の行を複写する。
        let filled = widened(values, host_len(self.width), stride, Frame::padded(self.height, down));
        let narrow = stride >> across.trailing_zeros();
        let lines = Frame::padded(self.height, down.saturating_mul(8)) >> down.trailing_zeros();
        let samples = deepened(reduced(&filled, stride, self.factors), narrow, lines);
        let blocks = [self.width.div_ceil(across).div_ceil(8), self.height.div_ceil(down).div_ceil(8)];
        Component::new((narrow, blocks), samples, (Quantizer::Chroma, [1, 1]), self.quality)
    }

    /// Y・Cb・Cr の三つの面。`pixels` は色を変えた後の画素。
    fn colors(self, pixels: &[[u8; 3]]) -> Vec<Component> {
        let channel = |index: usize| {
            pixels.iter().map(move |&[y, cb, cr]| match index {
                0 => y,
                1 => cb,
                _ => cr,
            })
        };
        vec![self.full(channel(0)), self.chroma(channel(1)), self.chroma(channel(2))]
    }
}

/// 灰色は一つ、色は Y・Cb・Cr の三つ、CMYK は黒を加えた四つの面。
pub(super) fn components(header: &Header, rows: &[u8]) -> Vec<Component> {
    let Header { width, height, quality, .. } = *header;
    let frame = Frame { width, height, factors: header.mcu(), quality };
    let count = host_len(width).saturating_mul(host_len(height));
    match header.pixels {
        Pixels::Gray => vec![frame.full(rows.iter().copied())],
        Pixels::Bgr => {
            let ycc: Vec<[u8; 3]> = rows.as_chunks::<3>().0.iter().take(count).map(|&pixel| converted(pixel)).collect();
            frame.colors(&ycc)
        }
        Pixels::Cmyk => {
            let pixels = rows.as_chunks::<4>().0.iter().take(count);
            let ycc: Vec<[u8; 3]> = pixels.clone().map(|&pixel| converted(tints(pixel))).collect();
            let mut parts = frame.colors(&ycc);
            parts.push(frame.full(pixels.map(|&[_, _, _, black]| !black)));
            parts
        }
    }
}
