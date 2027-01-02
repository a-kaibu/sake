//! 画素の形式 (D3DFORMAT) の読み書き。
//!
//! 節: D3D9.TEX.DECODE (符号の無い段は 2^n - 1 で割り、符号のある段は 2^(n-1) - 1 の逆数を掛けて -1 で止める)、D3D9.TEX.MISSING (無い色は、
//! 色のどれかがあれば 1、色が一つも無ければ 0。無いアルファは 1)、D3D9.TEX.DXT、D3D9.RT.UNORM、D3D9.DRAW.XZERO (描いた画素の X の桁は 0)。

mod channels;

use self::channels::{Lane, Channel, Shape, lane, signed, FIVES, FOURS, little, Lanes, filled};

use sake_num::{Absent, OrAbsent as _};
use super::block::{Block, texel};
use super::color::{Rgba, byte, color, each_byte, quantized, share};
use crate::geom::Rect;
use crate::single::floor_i32;
use sake_mem::guest::host_len;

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

use Lane::{Alpha, Blue, Green, Luminance, Red};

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
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
        let (shape, bytes, unused) = match code {
            20 => (Shape::Colors(false), 3, None),
            21 => (Shape::Colors(true), 4, None),
            22 => (Shape::Colors(false), 4, Some(lane(Alpha, 24, 8))),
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

    /// 番号 `at` の画素の、塊の番号と塊の中の番号。塊の一辺は 1 か 4 なので、テクセルごとの割り算をせずに桁で分ける。
    ///
    /// # 契約
    /// - 後: [`Self::side`] で割った商と余り @test(a_texel_splits_into_its_block_and_offset)
    pub(super) const fn split(self, at: usize) -> (usize, usize) {
        if matches!(self.shape, Shape::Block(_)) { (at >> 2, at & 3) } else { (at, 0) }
    }

    /// 画素が 4 バイトで、青・緑・赤の順の 8 ビットの形式 (A8R8G8B8 と X8R8G8B8) なら、読んだ語に立てるビット。
    ///
    /// # 契約
    /// - 拒む: その二つでなければ `None`
    /// - 後: A8R8G8B8 は 0、X8R8G8B8 はアルファの全て @test(four_samples_are_the_samples_taken_one_by_one)
    pub(super) const fn opaque_word(self) -> Option<u32> {
        match self.shape {
            Shape::Colors(true) if self.bytes == 4 => Some(0),
            Shape::Colors(false) if self.bytes == 4 => Some(0xFF00_0000),
            Shape::Colors(_) | Shape::Bytes(_) | Shape::Packed(_) | Shape::Block(_) | Shape::Palette(_) => None,
        }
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
        matches!(self.shape, Shape::Colors(_) | Shape::Bytes(_) | Shape::Palette(_))
    }

    /// 描く先のとき、混ぜが整数の計算になる形式か。
    ///
    /// # 契約
    /// - 後: 段がどれも 8 ビットで、明るさの段が無ければ真 (D3D9.BLEND.FORMAT) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn mixes_whole(self) -> bool {
        match self.shape {
            Shape::Colors(_) => true,
            Shape::Bytes(channels) => channels.iter().all(|channel| channel.lane != Lane::Luminance),
            Shape::Packed(_) | Shape::Block(_) | Shape::Palette(_) => false,
        }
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
    pub(super) fn whole(self, raw: &[u8], palette: &[Rgba<u8>]) -> Rgba<u8> {
        match self.shape {
            Shape::Colors(alpha) => match raw {
                &[blue, green, red, top] if alpha => [red, green, blue, top],
                &[blue, green, red] | &[blue, green, red, _] => [red, green, blue, u8::MAX],
                _ => [0; 4],
            },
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
    pub(super) fn real(self, raw: &[u8], at: u32, palette: &[Rgba<u8>]) -> Rgba {
        match self.shape {
            Shape::Colors(_) | Shape::Bytes(_) | Shape::Palette(_) => {
                // 配列の `map` は wasm で呼び出しが残るので、一つずつ書く。
                let [red, green, blue, alpha] = self.whole(raw, palette);
                [share(red), share(green), share(blue), share(alpha)]
            }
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
                let [red, green, blue, alpha] = each_byte(self.real(cell, at, &[]));
                place.copy_from_slice(&[blue, green, red, alpha]);
            }
        }
    }

    /// Clear が色 `color` (D3DCOLOR) で塗る画素のバイト。
    ///
    /// # 契約
    /// - 後: [`Self::write`] の画素で、使わない桁はアルファを丸めた値 (D3D9.CLEAR.X) @test(sake::guests d3d8scene::the_default_host_matches_windows)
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
    #[flux_rs::spec(fn(Self, [f32; _], &mut [u8]))]
    pub(super) fn write(self, color: Rgba, raw: &mut [u8]) {
        self.pack(color, None, raw);
    }

    /// 色の段と、段 `unused` があればそれを `raw` に詰める。
    ///
    /// # 契約
    /// - 後: 段ごとに丸めた値で、他の桁は 0。塊とパレットの形式は変えない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, [f32; _], Option<Channel>, &mut [u8]))]
    fn pack(self, [red, green, blue, alpha]: Rgba, unused: Option<Channel>, raw: &mut [u8]) {
        if let Shape::Colors(has_alpha) = self.shape {
            let top = if has_alpha || unused.is_some() { byte(alpha) } else { 0 };
            let made = [byte(blue), byte(green), byte(red), top];
            match <&mut [u8; 4]>::try_from(&mut *raw) {
                Ok(four) => *four = made,
                Err(_) => raw.iter_mut().zip(made).for_each(|(byte, value)| *byte = value),
            }
            return;
        }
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

#[cfg(test)]
mod tests;
