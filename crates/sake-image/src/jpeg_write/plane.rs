//! 画素から、ブロックに分ける成分の面を作る: 色の変換、端の複写、色差の間引き。

use sake_num::{Absent, Clamped, OrAbsent as _, host_len};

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
    /// MCU の中のブロックの数 (横と縦)。
    pub factors: [u32; 2],
    /// 量子化の表の値 (行の順)。
    steps: [u8; 64],
}

impl Component {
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
    let mut out = Vec::with_capacity(full.len() / across.saturating_mul(down).max(1));
    for band in full.chunks_exact(stride.saturating_mul(down)) {
        let mut sums: Vec<u16> = biases.into_iter().cycle().take(stride / across.max(1)).collect();
        for row in band.chunks_exact(stride) {
            for (sum, group) in sums.iter_mut().zip(row.chunks_exact(across)) {
                *sum = group.iter().fold(*sum, |sum, &value| sum.saturating_add(u16::from(value)));
            }
        }
        out.extend(sums.into_iter().map(|sum| u8::clamped(sum >> shift)));
    }
    out
}

/// 灰色は一つ、色は Y・Cb・Cr の三つの面。
pub(super) fn components(header: &Header, rows: &[u8]) -> Vec<Component> {
    let (width, height) = (host_len(header.width), host_len(header.height));
    let blocks = [header.width.div_ceil(8), header.height.div_ceil(8)];
    let padded = |side: u32, to: u32| host_len(side.div_ceil(to).saturating_mul(to));
    let quality = header.quality;
    let plane = move |samples, stride, blocks, (quantizer, factors): (Quantizer, [u32; 2])| Component { stride, blocks, samples, quantizer, factors, steps: quantizer.steps(quality) };
    match header.pixels {
        Pixels::Gray => {
            let stride = padded(header.width, 8);
            let samples = widened(rows.iter().copied(), width, stride, padded(header.height, 8));
            vec![plane(samples, stride, blocks, (Quantizer::Luma, [1, 1]))]
        }
        Pixels::Bgr => {
            let (pixels, _) = rows.as_chunks::<3>();
            let factors @ [across, down] = header.sampling.factors();
            let stride = padded(header.width, across.saturating_mul(8));
            let lines = padded(header.height, down.saturating_mul(8));
            // 色差の下の端は、間引いた後の行を複写する。
            let filled = padded(header.height, down);
            let half = [header.width.div_ceil(across).div_ceil(8), header.height.div_ceil(down).div_ceil(8)];
            let channel = |index: usize| {
                let values = pixels.iter().take(width.saturating_mul(height)).map(move |&pixel| {
                    let [y, cb, cr] = converted(pixel);
                    match index {
                        0 => y,
                        1 => cb,
                        _ => cr,
                    }
                });
                widened(values, width, stride, if index == 0 { lines } else { filled })
            };
            let narrow = stride / host_len(across).max(1);
            let chroma = |index| deepened(reduced(&channel(index), stride, factors), narrow, lines / host_len(down).max(1));
            vec![
                plane(channel(0), stride, blocks, (Quantizer::Luma, factors)),
                plane(chroma(1), narrow, half, (Quantizer::Chroma, [1, 1])),
                plane(chroma(2), narrow, half, (Quantizer::Chroma, [1, 1])),
            ]
        }
    }
}
