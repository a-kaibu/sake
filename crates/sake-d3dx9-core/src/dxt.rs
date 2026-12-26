//! DXT1 から DXT5 の塊の展開と圧縮。d3dx9_35 が面に読み込むときの規則 (kikizake の D3DX9.LOAD.DXT・DXTENC と
//! guest/d3dxtexdxt.golden)。
//!
//! 画素は [`crate::load`] と同じ A・R・G・B の単精度で扱う。塊は 4x4 画素で、色の 8 バイトは 565 の端の色二つと 2 ビットの番号 16 個。
//! DXT2・3 はその前に 4 ビットのアルファ 16 個、DXT4・5 は端のアルファ二つと 3 ビットの番号 16 個を置く。

use sake_cpu::ieee::Mode;
use sake_float::{Floats, Wide};
use sake_geom::Size;

mod arithmetic;
mod encode;
#[cfg(test)]
mod tests;

/// 塊の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    /// D3DFMT_DXT1: 色と、1 ビットの透明。
    Dxt1,
    /// D3DFMT_DXT2: 掛け済みの色と 4 ビットのアルファ。
    Dxt2,
    /// D3DFMT_DXT3: 色と 4 ビットのアルファ。
    Dxt3,
    /// D3DFMT_DXT4: 掛け済みの色と補間するアルファ。
    Dxt4,
    /// D3DFMT_DXT5: 色と補間するアルファ。
    Dxt5,
}

/// x87 の制御語の、0 の方向へ丸める指定。
const CHOP: u16 = 0x0C00;

/// 塊の一辺の画素の数。
pub const SIDE: u32 = 4;

/// 塊の画素 (行の順)。
type Block = [[f32; 4]; 16];

impl Codec {
    /// 全ての形式。
    pub const ALL: [Codec; 5] = [Codec::Dxt1, Codec::Dxt2, Codec::Dxt3, Codec::Dxt4, Codec::Dxt5];

    /// D3DFORMAT の値。
    ///
    /// # 契約
    /// - 後: 名前の 4 文字 @test(codes_round_trip)
    ///
    /// 篩型で絞らない: 形式はどれでも (表を引くだけ)
    #[must_use]
    pub const fn code(self) -> u32 {
        u32::from_le_bytes(match self {
            Codec::Dxt1 => *b"DXT1",
            Codec::Dxt2 => *b"DXT2",
            Codec::Dxt3 => *b"DXT3",
            Codec::Dxt4 => *b"DXT4",
            Codec::Dxt5 => *b"DXT5",
        })
    }

    /// D3DFORMAT の値の形式。塊の形式でなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 他の値は `None`
    /// - 後: その値の形式 @test(codes_round_trip)
    ///
    /// 篩型で絞らない: 値はどの値でも (表を引くだけ)
    #[must_use]
    pub fn from_code(code: u32) -> Option<Codec> {
        Codec::ALL.into_iter().find(|codec| codec.code() == code)
    }

    /// 一つの塊のバイト数。
    ///
    /// # 契約
    /// - 後: DXT1 は 8、他は 16 @test(encoded_blocks_have_the_codecs_size)
    ///
    /// 篩型で絞らない: 形式はどれでも (表を引くだけ)
    #[must_use]
    pub const fn block_bytes(self) -> u32 {
        match self {
            Codec::Dxt1 => 8,
            Codec::Dxt2 | Codec::Dxt3 | Codec::Dxt4 | Codec::Dxt5 => 16,
        }
    }

    /// 幅 `width` 画素の段の、塊の一行のバイト数。
    ///
    /// # 契約
    /// - 後: 塊の数 (幅を 4 で割って切り上げ、0 は 1) 掛ける塊のバイト数 @test(sizes_count_whole_blocks)
    ///
    /// 篩型で絞らない: 幅はどの値でも (収まらなければ最大で止まる)
    #[must_use]
    pub const fn row_bytes(self, width: u32) -> u32 {
        blocks(width).saturating_mul(self.block_bytes())
    }

    /// `size` の段のバイト数。
    ///
    /// # 契約
    /// - 後: 塊の行の数掛ける [`Codec::row_bytes`] @test(sizes_count_whole_blocks)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ最大で止まる)
    #[must_use]
    pub fn level_bytes(self, size: Size<u32>) -> u64 {
        u64::from(blocks(size.height)).saturating_mul(u64::from(self.row_bytes(size.width)))
    }

    /// 掛け済みの色か。
    const fn premultiplied(self) -> bool {
        matches!(self, Codec::Dxt2 | Codec::Dxt4)
    }
}

/// 一辺 `side` 画素を覆う塊の数。
const fn blocks(side: u32) -> u32 {
    if side == 0 { 1 } else { side.div_ceil(SIDE) }
}

/// 塊の中の `at` 番目の列 (行) の、段の中の位置。段からはみ出る列は、順に 0・0・1 番目の列を写した物。
fn placed(at: u32, start: u32, side: u32) -> u32 {
    let inside = side.saturating_sub(start).min(SIDE);
    let mut at = at;
    while at >= inside && at > 0 {
        at = u32::from(at == 3);
    }
    start.saturating_add(at)
}

/// 形式 `from` の `size` の段の塊を、形式 `to` の段へそのまま写すか。同じ形式で辺が 4 の倍数の段だけで、他は色にしてから塊にする。
///
/// # 契約
/// - 後: 同じ形式で幅も高さも 4 の倍数なら `true` @test(only_whole_blocks_are_copied)
///
/// 篩型で絞らない: 大きさはどの値でも (割るだけ)
#[must_use]
pub fn copied(from: Option<Codec>, to: Codec, size: Size<u32>) -> bool {
    from == Some(to) && size.width.is_multiple_of(SIDE) && size.height.is_multiple_of(SIDE)
}

/// `size` の段の `data` を画素 (行の順の A・R・G・B) にする。`control` は呼んだスレッドの x87 の制御語。塊が足りなければ `None`。
///
/// # 契約
/// - 拒む: `data` が [`Codec::level_bytes`] より短ければ `None`
/// - 後: `width * height` 画素 @test(decoded_levels_have_every_pixel) @test(sake::guests d3dxtexdxt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさとバイトはどの値でも (足りなければ `None`)
#[must_use]
pub fn decode(codec: Codec, data: &[u8], size: Size<u32>, control: u16) -> Option<Vec<[f32; 4]>> {
    let x87 = Decoder(Floats::new(Mode::NEAREST, control));
    let Size { width, height } = size;
    let count = usize::try_from(u64::from(width).checked_mul(u64::from(height))?).ok()?;
    let stride = usize::try_from(codec.block_bytes()).ok()?;
    let across = usize::try_from(blocks(width)).ok()?;
    if u64::try_from(data.len()).ok()? < codec.level_bytes(size) {
        return None;
    }
    let mut made = Vec::with_capacity(count);
    for y in 0..height {
        for x in 0..width {
            let block = usize::try_from(y / SIDE).ok()?.checked_mul(across)?.checked_add(usize::try_from(x / SIDE).ok()?)?;
            let from = block.checked_mul(stride)?;
            let bytes = data.get(from..from.checked_add(stride)?)?;
            made.push(x87.texel(codec, bytes, (y % SIDE).saturating_mul(SIDE).saturating_add(x % SIDE))?);
        }
    }
    Some(made)
}

/// 展開の計算をする x87。呼び出し側の精度で式を計算し、変数に置くたびに単精度へ丸める。
#[derive(Clone, Copy)]
struct Decoder(Floats);

impl Decoder {
    fn wide(self, value: f32) -> Wide {
        self.0.single(value.to_bits()).wide()
    }

    fn stored(value: Wide) -> f32 {
        f32::from_bits(value.single().bits())
    }

    fn times(self, value: f32, by: f32) -> f32 {
        Decoder::stored(self.wide(value) * self.wide(by))
    }

    /// `from` から `to` へ `part` の所の値。
    fn between(self, from: f32, to: f32, part: f32) -> f32 {
        Decoder::stored(self.wide(from) + (self.wide(to) - self.wide(from)) * self.wide(part))
    }

    /// 塊 `bytes` の `at` 番目の画素。
    fn texel(self, codec: Codec, bytes: &[u8], at: u32) -> Option<[f32; 4]> {
        let color = bytes.last_chunk::<8>()?;
        let [a0, a1, b0, b1, i0, i1, i2, i3] = *color;
        let (first, second) = (u16::from_le_bytes([a0, a1]), u16::from_le_bytes([b0, b1]));
        let index = u32::from_le_bytes([i0, i1, i2, i3]) >> (at.saturating_mul(2) % 32) & 3;
        let [red, green, blue] = self.mixed(first, second, index);
        let alpha = match codec {
            Codec::Dxt1 => {
                if first <= second && index == 3 {
                    0.0
                } else {
                    1.0
                }
            }
            Codec::Dxt2 | Codec::Dxt3 => {
                let word = u64::from_le_bytes(*bytes.first_chunk()?);
                let [low, ..] = (word >> (at.saturating_mul(4) % 64)).to_le_bytes();
                self.times(f32::from(low & 15), 1.0 / 15.0)
            }
            Codec::Dxt4 | Codec::Dxt5 => {
                let [end0, end1, n0, n1, n2, n3, n4, n5] = *bytes.first_chunk()?;
                let numbers = u64::from_le_bytes([n0, n1, n2, n3, n4, n5, 0, 0]);
                let [low, ..] = (numbers >> (at.saturating_mul(3) % 64)).to_le_bytes();
                self.interpolated(end0, end1, low & 7)
            }
        };
        let divided = |value: f32| {
            if !codec.premultiplied() {
                value
            } else if alpha == 0.0 {
                0.0
            } else {
                Decoder::stored(self.wide(value) * (self.wide(1.0) / self.wide(alpha))).min(1.0)
            }
        };
        Some([alpha, divided(red), divided(green), divided(blue)])
    }

    /// 端の色 `first`・`second` の塊の、番号 `index` の色。`first` が大きければ 4 色、そうでなければ 3 色と黒。
    fn mixed(self, first: u16, second: u16, index: u32) -> [f32; 3] {
        let (from, to) = (self.unpacked(first), self.unpacked(second));
        let four = first > second;
        let part = match index {
            0 => return from,
            1 => return to,
            2 if four => 1.0 / 3.0,
            2 => 0.5,
            _ if four => 2.0 / 3.0,
            _ => return [0.0; 3],
        };
        let ([a, b, c], [d, e, f]) = (from, to);
        [self.between(a, d, part), self.between(b, e, part), self.between(c, f, part)]
    }

    /// 565 の色の赤・緑・青 (0 から 1)。
    fn unpacked(self, word: u16) -> [f32; 3] {
        let unit = |shift: u32, top: u16| self.times(f32::from(word >> shift & top), 1.0 / f32::from(top));
        [unit(11, 31), unit(5, 63), unit(0, 31)]
    }

    /// DXT4・5 の端 `first`・`second` の、番号 `index` のアルファ。
    fn interpolated(self, first: u8, second: u8, index: u8) -> f32 {
        let (from, to) = (self.times(f32::from(first), 1.0 / 255.0), self.times(f32::from(second), 1.0 / 255.0));
        let mix = |steps: u8| {
            let near = index.saturating_sub(1);
            let sum = self.wide(f32::from(steps.saturating_sub(near))) * self.wide(from) + self.wide(f32::from(near)) * self.wide(to);
            Decoder::stored(sum * self.wide(1.0 / f32::from(steps)))
        };
        match index {
            0 => from,
            1 => to,
            _ if first > second => mix(7),
            6 => 0.0,
            7 => 1.0,
            _ => mix(5),
        }
    }
}

/// 565 の色の赤・緑・青 (0 から 1)。
fn unpacked(word: u16) -> [f32; 3] {
    let unit = |shift: u32, top: u16| f32::from(word >> shift & top) * (1.0 / f32::from(top));
    [unit(11, 31), unit(5, 63), unit(0, 31)]
}

/// `size` の画素 `colors` (行の順の A・R・G・B) を塊にする。`dither` は塊ごとの誤差拡散 (D3DX_FILTER_DITHER)。`control` は呼んだスレッドの x87 の制御語
/// (d3dx はその精度のまま、0 の方向へ丸めて計算する)。画素が足りないか、d3dx が表の外を読む塊があれば `None`。
///
/// # 契約
/// - 拒む: `colors` が `width * height` より少ないか、表の外を読む塊 (kikizake の D3DX9.LOAD.FORMAT) は `None`
/// - 後: [`Codec::level_bytes`] バイト @test(encoded_blocks_have_the_codecs_size) @test(sake::guests d3dxtexdxt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさと画素はどの値でも (作れなければ `None`)
#[must_use]
pub fn encode(codec: Codec, colors: &[[f32; 4]], size: Size<u32>, dither: bool, control: u16) -> Option<Vec<u8>> {
    let x87 = Floats::new(Mode::NEAREST, control | CHOP);
    let Size { width, height } = size;
    if width == 0 || height == 0 {
        return None;
    }
    let mut made = Vec::new();
    for top in (0..height).step_by(4) {
        for left in (0..width).step_by(4) {
            let mut block: Block = [[0.0; 4]; 16];
            for (at, slot) in (0u32..).zip(&mut block) {
                let y = placed(at / SIDE, top, height);
                let x = placed(at % SIDE, left, width);
                let index = u64::from(y).checked_mul(u64::from(width))?.checked_add(u64::from(x))?;
                *slot = *colors.get(usize::try_from(index).ok()?)?;
            }
            encode::block(x87, codec, block, dither, &mut made)?;
        }
    }
    Some(made)
}

