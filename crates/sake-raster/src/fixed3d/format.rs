//! 画素の形式 (D3DFORMAT) の読み書き。
//!
//! 節: D3D9.TEX.DECODE (符号の無い段は 2^n - 1 で割り、符号のある段は 2^(n-1) - 1 の逆数を掛けて -1 で止める)、D3D9.TEX.MISSING (無い色は、
//! 色のどれかがあれば 1、色が一つも無ければ 0。無いアルファは 1)、D3D9.TEX.DXT、D3D9.RT.UNORM、D3D9.DRAW.XZERO (描いた画素の X の桁は 0)。

use sake_num::{Absent, OrAbsent as _};
use super::block::{Block, texel};
use super::color::{Rgba, byte, color, quantized, share};
use crate::geom::Rect;
use crate::single::floor_i32;
use sake_mem::guest::host_len;

/// 段の役。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    /// 赤 (凹凸の形式の U)。
    Red,
    /// 緑 (凹凸の形式の V)。
    Green,
    /// 青 (凹凸の形式の W)。
    Blue,
    /// アルファ (凹凸の形式の Q)。
    Alpha,
    /// 明るさ。無い色の全てに入る。
    Luminance,
}

/// 画素の語の中の一つの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Channel {
    /// 役。
    lane: Lane,
    /// 一番下の桁。
    shift: u32,
    /// 桁の数。
    bits: u32,
    /// 符号があるか。
    signed: bool,
}

/// 画素の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// 段がどれも符号の無い 8 ビット。
    Bytes(&'static [Channel]),
    /// 他の、段を語に詰めた形式。
    Packed(&'static [Channel]),
    /// DXT1 から DXT5 の、4 × 4 画素の塊。
    Block(Block),
    /// パレットの番号。後ろにアルファのバイトがあれば真。
    Palette(bool),
}

/// 画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// 並べ方。
    shape: Shape,
    /// 画素か塊のバイト数。
    bytes: usize,
    /// 使わない (X の) 桁。Clear だけがアルファを書く。
    unused: Option<Channel>,
}

/// 符号の無い段。
///
/// # 契約
/// - 後: 欄をそのまま持つ段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数は表の定数
const fn lane(lane: Lane, shift: u32, bits: u32) -> Channel {
    Channel { lane, shift, bits, signed: false }
}

/// 符号のある段。
///
/// # 契約
/// - 後: 欄をそのまま持つ段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数は表の定数
const fn signed(lane: Lane, shift: u32, bits: u32) -> Channel {
    Channel { lane, shift, bits, signed: true }
}

use Lane::{Alpha, Blue, Green, Luminance, Red};

/// 青・緑・赤のバイトの並び。
const BGR: &[Channel] = &[lane(Blue, 0, 8), lane(Green, 8, 8), lane(Red, 16, 8)];
/// 青・緑・赤・アルファのバイトの並び。
const BGRA: &[Channel] = &[lane(Blue, 0, 8), lane(Green, 8, 8), lane(Red, 16, 8), lane(Alpha, 24, 8)];
/// 5・5・5 ビットの青・緑・赤。
const FIVES: &[Channel] = &[lane(Blue, 0, 5), lane(Green, 5, 5), lane(Red, 10, 5)];
/// 4・4・4 ビットの青・緑・赤。
const FOURS: &[Channel] = &[lane(Blue, 0, 4), lane(Green, 4, 4), lane(Red, 8, 4)];

/// 行ごとに並ぶ画素。
#[derive(Debug)]
pub struct Rows<T> {
    /// 全ての行のバイト。
    pub bytes: T,
    /// 一行のバイト数。
    pub pitch: usize,
}

impl Format {
    /// D3DFORMAT の番号 `code` の形式。
    ///
    /// # 契約
    /// - 拒む: 色として読む方法を測っていない番号なら `None`
    /// - 後: 段の並び @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
        let (shape, bytes, unused) = match code {
            20 => (Shape::Bytes(BGR), 3, None),
            21 => (Shape::Bytes(BGRA), 4, None),
            22 => (Shape::Bytes(BGR), 4, Some(lane(Alpha, 24, 8))),
            23 => (Shape::Packed(const { &[lane(Blue, 0, 5), lane(Green, 5, 6), lane(Red, 11, 5)] }), 2, None),
            24 => (Shape::Packed(FIVES), 2, Some(lane(Alpha, 15, 1))),
            25 => (Shape::Packed(const { &[lane(Blue, 0, 5), lane(Green, 5, 5), lane(Red, 10, 5), lane(Alpha, 15, 1)] }), 2, None),
            26 => (Shape::Packed(const { &[lane(Blue, 0, 4), lane(Green, 4, 4), lane(Red, 8, 4), lane(Alpha, 12, 4)] }), 2, None),
            27 => (Shape::Packed(const { &[lane(Blue, 0, 2), lane(Green, 2, 3), lane(Red, 5, 3)] }), 1, None),
            28 => (Shape::Bytes(const { &[lane(Alpha, 0, 8)] }), 1, None),
            29 => (Shape::Packed(const { &[lane(Blue, 0, 2), lane(Green, 2, 3), lane(Red, 5, 3), lane(Alpha, 8, 8)] }), 2, None),
            30 => (Shape::Packed(FOURS), 2, Some(lane(Alpha, 12, 4))),
            31 => (Shape::Packed(const { &[lane(Red, 0, 10), lane(Green, 10, 10), lane(Blue, 20, 10), lane(Alpha, 30, 2)] }), 4, None),
            32 => (Shape::Bytes(const { &[lane(Red, 0, 8), lane(Green, 8, 8), lane(Blue, 16, 8), lane(Alpha, 24, 8)] }), 4, None),
            34 => (Shape::Packed(const { &[lane(Red, 0, 16), lane(Green, 16, 16)] }), 4, None),
            35 => (Shape::Packed(const { &[lane(Blue, 0, 10), lane(Green, 10, 10), lane(Red, 20, 10), lane(Alpha, 30, 2)] }), 4, None),
            36 => (Shape::Packed(const { &[lane(Red, 0, 16), lane(Green, 16, 16), lane(Blue, 32, 16), lane(Alpha, 48, 16)] }), 8, None),
            40 => (Shape::Palette(true), 2, None),
            41 => (Shape::Palette(false), 1, None),
            50 => (Shape::Bytes(const { &[lane(Luminance, 0, 8)] }), 1, None),
            51 => (Shape::Bytes(const { &[lane(Luminance, 0, 8), lane(Alpha, 8, 8)] }), 2, None),
            52 => (Shape::Packed(const { &[lane(Luminance, 0, 4), lane(Alpha, 4, 4)] }), 1, None),
            60 => (Shape::Packed(const { &[signed(Red, 0, 8), signed(Green, 8, 8)] }), 2, None),
            61 => (Shape::Packed(const { &[signed(Red, 0, 5), signed(Green, 5, 5), lane(Luminance, 10, 6)] }), 2, None),
            62 => (Shape::Packed(const { &[signed(Red, 0, 8), signed(Green, 8, 8), lane(Luminance, 16, 8)] }), 4, Some(lane(Alpha, 24, 8))),
            63 => (Shape::Packed(const { &[signed(Red, 0, 8), signed(Green, 8, 8), signed(Blue, 16, 8), signed(Alpha, 24, 8)] }), 4, None),
            64 => (Shape::Packed(const { &[signed(Red, 0, 16), signed(Green, 16, 16)] }), 4, None),
            67 => (Shape::Packed(const { &[signed(Red, 0, 10), signed(Green, 10, 10), signed(Blue, 20, 10), lane(Alpha, 30, 2)] }), 4, None),
            81 => (Shape::Packed(const { &[lane(Luminance, 0, 16)] }), 2, None),
            0x3154_5844 => (Shape::Block(Block::Cut), Block::Cut.size(), None),
            0x3254_5844 | 0x3354_5844 => (Shape::Block(Block::Listed), Block::Listed.size(), None),
            0x3454_5844 | 0x3554_5844 => (Shape::Block(Block::Mixed), Block::Mixed.size(), None),
            _ => return None,
        };
        Some(Format { shape, bytes, unused })
    }

    /// 画素か塊のバイト数。
    ///
    /// # 契約
    /// - 後: 1 から 16 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 表の数を返すだけ
    pub(super) const fn bytes(self) -> usize {
        self.bytes
    }

    /// 塊の一辺の画素の数。
    ///
    /// # 契約
    /// - 後: DXT なら 4、他は 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> usize{v: v == 1 || v == 4})]
    pub(super) const fn side(self) -> usize {
        if matches!(self.shape, Shape::Block(_)) { 4 } else { 1 }
    }

    /// パレットの番号の形式か。
    ///
    /// # 契約
    /// - 後: P8 と A8P8 なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_indexed(self) -> bool {
        matches!(self.shape, Shape::Palette(_))
    }

    /// 段がどれも符号の無い 8 ビットの形式か。
    ///
    /// # 契約
    /// - 後: パレットの形式も真。標本は整数の計算になる @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) const fn is_whole(self) -> bool {
        matches!(self.shape, Shape::Bytes(_) | Shape::Palette(_))
    }

    /// 描く先のとき、混ぜが整数の計算になる形式か。
    ///
    /// # 契約
    /// - 後: 段がどれも 8 ビットで、明るさの段が無ければ真 (D3D9.BLEND.FORMAT) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn mixes_whole(self) -> bool {
        matches!(self.shape, Shape::Bytes(channels) if channels.iter().all(|channel| channel.lane != Lane::Luminance))
    }

    /// 線形の標本が整数の計算になる形式か。
    ///
    /// # 契約
    /// - 後: パレットと塊の形式と、[`Self::mixes_whole`] の形式なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn sums_whole(self) -> bool {
        self.is_indexed() || self.side() == 4 || self.mixes_whole()
    }

    /// 使わない (X の) 桁があるか。
    ///
    /// # 契約
    /// - 後: 桁の余る形式なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) const fn is_padded(self) -> bool {
        self.unused.is_some()
    }

    /// 画素 `raw` の四つの 8 ビットの値。`palette` は今のパレット。
    ///
    /// # 契約
    /// - 前: [`Self::is_whole`] の形式 @caller
    /// - 後: 段の値。無い段は [`filled`] の値。パレットの形式は番号の色で、アルファは P8 なら色の、A8P8 なら自分のもの @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素はどの値でも (桁を取り出すだけ)
    pub(super) fn whole(self, raw: &[u8], palette: &[Rgba<u8>]) -> Rgba<u8> {
        match self.shape {
            Shape::Bytes(channels) => {
                let mut lanes = Lanes::default();
                for (value, channel) in raw.iter().zip(channels) {
                    lanes.put(channel.lane, *value);
                }
                filled(lanes, u8::MAX)
            }
            Shape::Palette(own) => {
                let index = raw.first().copied().absent(Absent::Empty, 0);
                let [red, green, blue, alpha] = palette.get(usize::from(index)).copied().absent_default(Absent::PastEnd);
                [red, green, blue, if own { raw.get(1).copied().absent(Absent::PastEnd, 0) } else { alpha }]
            }
            Shape::Packed(_) | Shape::Block(_) => [0; 4],
        }
    }

    /// 画素 `raw` の四つの割合。塊の形式では `at` (0 から 15) が塊の中の画素を選ぶ。`palette` は今のパレット。
    ///
    /// # 契約
    /// - 後: 段の値。無い段は [`filled`] の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素はどの値でも (桁を取り出すだけ)
    pub(super) fn real(self, raw: &[u8], at: u32, palette: &[Rgba<u8>]) -> Rgba {
        match self.shape {
            Shape::Bytes(_) | Shape::Palette(_) => self.whole(raw, palette).map(share),
            Shape::Block(kind) => texel(kind, raw, at).absent_default(Absent::PastEnd).map(share),
            Shape::Packed(channels) => {
                let word = little(raw);
                let mut lanes = Lanes::default();
                for channel in channels {
                    lanes.put(channel.lane, channel.read(word));
                }
                filled(lanes, 1.0)
            }
        }
    }

    /// `raw` の画素のうち矩形 `part` の中を、青・緑・赤・アルファの 8 ビットにして `into` の
    /// 同じ位置に書く。塊の形式では `raw` の一行が塊の一段。
    ///
    /// # 契約
    /// - 後: 矩形の中で両方の領域に収まる画素は、段を 8 ビットに丸めた値で、無い段は [`filled`] の値。他のバイトは変わらない @test(blocks_unpack_to_their_texels) @test(sake::guests d3d9format::the_default_host_matches_windows)
    /// - 変える: into
    ///
    /// 篩型で絞らない: 矩形はどの値でも (収まらない画素は書かない)
    #[flux_rs::spec(fn(Self, Rows<&[u8]>, Rect<u32>, Rows<&mut [u8]>))]
    pub fn unpack_into(self, raw: Rows<&[u8]>, part: Rect<u32>, into: Rows<&mut [u8]>) {
        let side: u32 = if self.side() == 1 { 1 } else { 4 };
        let index = host_len;
        for y in part.top..part.bottom {
            for x in part.left..part.right {
                let cell = index(y.checked_div(side).absent(Absent::DividedByZero, 0)).saturating_mul(raw.pitch).saturating_add(index(x.checked_div(side).absent(Absent::DividedByZero, 0)).saturating_mul(self.bytes));
                let place = index(y).saturating_mul(into.pitch).saturating_add(index(x).saturating_mul(4));
                let (Some(cell), Some(place)) = (raw.bytes.get(cell..cell.saturating_add(self.bytes)), into.bytes.get_mut(place..place.saturating_add(4))) else { continue };
                let at = y.checked_rem(side).absent(Absent::DividedByZero, 0).saturating_mul(side).saturating_add(x.checked_rem(side).absent(Absent::DividedByZero, 0));
                let [red, green, blue, alpha] = self.real(cell, at, &[]).map(byte);
                place.copy_from_slice(&[blue, green, red, alpha]);
            }
        }
    }

    /// Clear が色 `color` (D3DCOLOR) で塗る画素のバイト。
    ///
    /// # 契約
    /// - 後: [`Self::write`] の画素で、使わない桁はアルファを丸めた値 (D3D9.CLEAR.X) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色はどの値でも (桁を詰めるだけ)
    #[must_use]
    pub fn cleared(self, code: u32) -> Vec<u8> {
        let mut raw = vec![0; self.bytes];
        self.pack(color(code), self.unused, &mut raw);
        raw
    }

    /// 色 `color` の画素を `raw` に書く。
    ///
    /// # 契約
    /// - 後: 段ごとに丸めた値で、使わない桁は 0 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: raw
    ///
    /// 篩型で絞らない: 色はどの値でも (範囲で止める)
    #[flux_rs::spec(fn(Self, [f32; _], &mut [u8]))]
    pub(super) fn write(self, color: Rgba, raw: &mut [u8]) {
        self.pack(color, None, raw);
    }

    /// 色の段と、段 `unused` があればそれを `raw` に詰める。
    ///
    /// # 契約
    /// - 後: 段ごとに丸めた値で、他の桁は 0。塊とパレットの形式は変えない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: raw
    ///
    /// 篩型で絞らない: 色はどの値でも (範囲で止める)
    #[flux_rs::spec(fn(Self, [f32; _], Option<Channel>, &mut [u8]))]
    fn pack(self, [red, green, blue, alpha]: Rgba, unused: Option<Channel>, raw: &mut [u8]) {
        let (Shape::Bytes(channels) | Shape::Packed(channels)) = self.shape else { return };
        let mut word = 0u64;
        for channel in channels.iter().chain(unused.as_ref()) {
            let value = match channel.lane {
                Lane::Red | Lane::Luminance => red,
                Lane::Green => green,
                Lane::Blue => blue,
                Lane::Alpha => alpha,
            };
            word |= u64::from(channel.raw(value)).unbounded_shl(channel.shift);
        }
        for (byte, value) in raw.iter_mut().zip(word.to_le_bytes()) {
            *byte = value;
        }
    }
}

/// 画素のバイトの、小さい端の語。
///
/// # 契約
/// - 後: 八つまでのバイトを下から並べた語 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (並べるだけ)
fn little(raw: &[u8]) -> u64 {
    let mut bytes = [0; 8];
    for (byte, value) in bytes.iter_mut().zip(raw) {
        *byte = *value;
    }
    u64::from_le_bytes(bytes)
}

impl Channel {
    /// 語 `word` の中のこの段の割合。
    ///
    /// # 契約
    /// - 後: 符号の無い段は一番大きい値で割った割合、符号のある段は一番大きい値の逆数を掛けて -1 で止めた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (桁を取り出すだけ)
    fn read(self, word: u64) -> f32 {
        let unused = u64::BITS.saturating_sub(self.bits);
        let top = word.unbounded_shl(unused.saturating_sub(self.shift));
        if self.signed {
            let [low, high, ..] = top.cast_signed().unbounded_shr(unused).to_le_bytes();
            let most = i16::MAX.unbounded_shr(16u32.saturating_sub(self.bits));
            return (f32::from(i16::from_le_bytes([low, high])) * (1.0 / f32::from(most))).max(-1.0);
        }
        let [low, high, ..] = top.unbounded_shr(unused).to_le_bytes();
        let most = u16::MAX.unbounded_shr(16u32.saturating_sub(self.bits));
        f32::from(u16::from_le_bytes([low, high])) / f32::from(most)
    }
}

impl Channel {
    /// 値 `value` を書く桁。
    ///
    /// # 契約
    /// - 後: 符号の無い段は 0 から 1、符号のある段は -1 から 1 で止め、一番大きい値を掛けて最も近い整数 (半分は偶数) へ丸めた値の下の桁 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (範囲で止める)
    fn raw(self, value: f32) -> u32 {
        if !self.signed {
            return quantized(value, self.bits);
        }
        let most = i16::MAX.unbounded_shr(16u32.saturating_sub(self.bits));
        let made = floor_i32((f64::from(value.clamp(-1.0, 1.0)) * f64::from(most)).round_ties_even()).cast_unsigned();
        made & u32::MAX.unbounded_shr(u32::BITS.saturating_sub(self.bits))
    }
}

/// 形式の持つ段の値。
#[derive(Clone, Copy, Debug, Default)]
struct Lanes<T> {
    /// 赤。
    red: Option<T>,
    /// 緑。
    green: Option<T>,
    /// 青。
    blue: Option<T>,
    /// アルファ。
    alpha: Option<T>,
    /// 明るさ。
    luminance: Option<T>,
}

impl<T> Lanes<T> {
    /// 段 `lane` に値を置く。
    ///
    /// # 契約
    /// - 後: 段の値が `value` @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Lane, T))]
    fn put(&mut self, lane: Lane, value: T) {
        let place = match lane {
            Lane::Red => &mut self.red,
            Lane::Green => &mut self.green,
            Lane::Blue => &mut self.blue,
            Lane::Alpha => &mut self.alpha,
            Lane::Luminance => &mut self.luminance,
        };
        *place = Some(value);
    }
}

/// 無い段を埋めた四つの値。`full` は全てを表す値。
///
/// # 契約
/// - 後: 無い色は、明るさがあればその値、色のどれかがあれば `full`、無ければ 0。無いアルファは `full` @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn filled<T: Copy + Default>(lanes: Lanes<T>, full: T) -> Rgba<T> {
    let Lanes { red, green, blue, alpha, luminance } = lanes;
    let none = red.or(green).or(blue).is_none();
    let missing = luminance.absent(Absent::Omitted, if none { T::default() } else { full });
    [red.absent(Absent::Omitted, missing), green.absent(Absent::Omitted, missing), blue.absent(Absent::Omitted, missing), alpha.absent(Absent::Omitted, full)]
}

#[cfg(test)]
mod tests;
