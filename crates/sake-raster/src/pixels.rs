//! 画素の色のビットの並び。GDI の DIB と DirectDraw の面が共に使う。
//!
//! 16 ビットの 5-6-5・5-5-5 と 24・32 ビットの 8-8-8 の色マスク ([`Masks`])、8 ビットのチャンネルと生の画素の
//! 値の間の変換 ([`Masks::pack`]・[`Masks::unpack`])、バイトの境に揃った画素のメモリの読み書き
//! ([`read_le`]・[`write_le`]) をここだけに置く。

use crate::color::Rgb;
use crate::geom::Span;

/// 赤・緑・青の色マスク (どれも連続したビット。定数は幅 8 以下、[`Masks::from_words`] は 5 以上で重ならない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Masks {
    red: u32,
    green: u32,
    blue: u32,
}

/// チャンネルを 8 ビットへ広げるときの下の桁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widen {
    /// 上のビットを下へ繰り返す (GDI: 5 ビットの 31 は 255)。
    Repeat,
    /// 下の桁は 0 (Direct3D のソフトウェアラスタライザ: 5 ビットの 31 は 248 — d3d7tex.golden)。
    Zero,
}

/// 三つのチャンネルの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channels {
    /// 赤。
    pub red: u32,
    /// 緑。
    pub green: u32,
    /// 青。
    pub blue: u32,
}

impl From<Rgb> for Channels {
    fn from(Rgb { red, green, blue }: Rgb) -> Self {
        Self { red: red.into(), green: green.into(), blue: blue.into() }
    }
}

impl Masks {
    /// 16 ビット、赤 0xF800・緑 0x07E0・青 0x001F。
    pub const RGB565: Masks = Masks { red: 0xF800, green: 0x07E0, blue: 0x001F };
    /// 16 ビット、赤 0x7C00・緑 0x03E0・青 0x001F (上の 1 ビットは色に使わない)。
    pub const RGB555: Masks = Masks { red: 0x7C00, green: 0x03E0, blue: 0x001F };
    /// 24・32 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF。
    pub const RGB888: Masks = Masks { red: 0x00FF_0000, green: 0x0000_FF00, blue: 0x0000_00FF };

    /// BI_BITFIELDS の赤・緑・青のマスク `words` から。GDI の LoadBitmapA で測った幅 (5・6・8・10) を含む、
    /// 5 以上の幅の連続したビットのマスクだけを受け付ける。
    ///
    /// # 契約
    /// - 拒む: 0 か連続しないマスク、幅が 5 未満のマスク、重なるマスクは `None` @test(masks_from_words_take_contiguous_fields)
    /// - 後: そのマスク @test(masks_from_words_take_contiguous_fields)
    #[must_use]
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    pub const fn from_words(words: [u32; 3]) -> Option<Masks> {
        let [red, green, blue] = words;
        if !wide_field(red) || !wide_field(green) || !wide_field(blue) || red & green != 0 || red & blue != 0 || green & blue != 0 {
            return None;
        }
        Some(Masks { red, green, blue })
    }

    /// 赤・緑・青の順のマスク。
    ///
    /// # 契約
    /// - 後: 赤・緑・青の順のマスク @test(masks_pack_and_unpack_each_channel)
    #[must_use]
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    pub const fn words(self) -> [u32; 3] {
        [self.red, self.green, self.blue]
    }

    /// BI_BITFIELDS の見出しに続く 3 DWORD (赤・緑・青の順、リトルエンディアン)。
    ///
    /// # 契約
    /// - 後: 赤・緑・青のマスクをリトルエンディアンで並べた 12 バイト @test(masks_pack_and_unpack_each_channel)
    #[must_use]
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    pub const fn bitfields(self) -> [u8; 12] {
        let [r0, r1, r2, r3] = self.red.to_le_bytes();
        let [g0, g1, g2, g3] = self.green.to_le_bytes();
        let [b0, b1, b2, b3] = self.blue.to_le_bytes();
        [r0, r1, r2, r3, g0, g1, g2, g3, b0, b1, b2, b3]
    }

    /// 赤・緑・青の各チャンネルの最大の値 (マスクを下へ寄せた値)。
    ///
    /// # 契約
    /// - 後: 各マスクを下の 0 の数だけ右へずらした値 @test(masks_pack_and_unpack_each_channel)
    #[must_use]
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    pub const fn limits(self) -> [u32; 3] {
        [self.red >> self.red.trailing_zeros(), self.green >> self.green.trailing_zeros(), self.blue >> self.blue.trailing_zeros()]
    }

    /// チャンネルの幅に収めた値 (赤・緑・青) を生の画素の値に並べる。幅の外のビットは捨てる。
    ///
    /// # 契約
    /// - 後: 各値をマスクの位置へずらしてマスクで切った値の論理和 @test(masks_pack_and_unpack_each_channel)
    #[must_use]
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    pub const fn join(self, Channels { red, green, blue }: Channels) -> u32 {
        ((red << self.red.trailing_zeros()) & self.red) | ((green << self.green.trailing_zeros()) & self.green) | ((blue << self.blue.trailing_zeros()) & self.blue)
    }

    /// 8 ビットのチャンネル (赤・緑・青) を生の画素の値にする。各チャンネルは上のビットを取る (切り捨て)。
    ///
    /// # 契約
    /// - 後: 各チャンネルの上の (マスクの幅) ビットをマスクの位置へ置いた値の論理和 @test(masks_pack_and_unpack_each_channel)
    #[must_use]
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    pub const fn pack(self, Channels { red, green, blue }: Channels) -> u32 {
        place_channel(self.red, red) | place_channel(self.green, green) | place_channel(self.blue, blue)
    }

    /// 生の画素の値の赤・緑・青を 8 ビットへ広げる。マスクの外のビットは見ない。
    ///
    /// # 契約
    /// - 後: 各マスクのビットを上へ寄せ、下の桁を `widen` で埋めた 8 ビット @test(masks_pack_and_unpack_each_channel)
    #[must_use]
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    pub const fn unpack(self, raw: u32, widen: Widen) -> [u8; 3] {
        [widen_field(self.red, raw, widen), widen_field(self.green, raw, widen), widen_field(self.blue, raw, widen)]
    }
}

/// マスク `mask` が幅 5 以上の連続したビットか。
///
/// # 契約
/// - 後: 0 でなく、下へ寄せると下から続く 1 の並びで、その数が 5 以上なら真 @test(masks_from_words_take_contiguous_fields)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
const fn wide_field(mask: u32) -> bool {
    if mask == 0 {
        return false;
    }
    let low = mask >> mask.trailing_zeros();
    low & low.wrapping_add(1) == 0 && low.count_ones() >= 5
}

/// 8 ビットのチャンネルの上の (マスクの幅) ビットを、マスクの位置へ置く。
const fn place_channel(mask: u32, channel: u32) -> u32 {
    let drop = 8u32.saturating_sub(mask.count_ones());
    (channel >> drop) << mask.trailing_zeros()
}

/// マスクのビットを 8 ビットへ広げる。
///
/// # 契約
/// - 後: マスクのビットを 8 ビットの上へ寄せ、下の桁を `widen` で埋めた値。幅が 8 より広ければ上の 8 ビット (GDI の LoadBitmapA で測った 10 ビットの BI_BITFIELDS、guest/loadbitmap.golden の bitfields32) @test(masks_from_words_take_contiguous_fields)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
const fn widen_field(mask: u32, raw: u32, widen: Widen) -> u8 {
    let width = mask.count_ones();
    if width == 0 {
        return 0;
    }
    let value = ((raw & mask) >> mask.trailing_zeros()) >> width.saturating_sub(8);
    let width = if width > 8 { 8 } else { width };
    let drop = 8u32.saturating_sub(width);
    let high = value << drop;
    let low = match widen {
        Widen::Repeat => high >> width,
        Widen::Zero => 0,
    };
    let [byte, ..] = (high | low).to_le_bytes();
    byte
}

/// バイトの境に揃った画素 (1 から 4 バイト) の生の値を `bytes` の範囲から読む。
///
/// # 契約
/// - 拒む: `len` が 1 から 4 でないか、バイト列が足りなければ `None` @test(pixels_read_and_write_their_bytes)
/// - 後: 範囲のバイトのリトルエンディアンの値 @test(pixels_read_and_write_their_bytes)
#[must_use]
///
/// 篩型で絞らない: 位置と長さはどの値でも (届かなければ None — パニックしない)
pub fn read_le(bytes: &[u8], Span { start: at, len }: Span<usize>) -> Option<u32> {
    if !(1..=4).contains(&len) {
        return None;
    }
    let part = bytes.get(at..at.checked_add(len)?)?;
    let mut word = [0u8; 4];
    word.get_mut(..len)?.copy_from_slice(part);
    Some(u32::from_le_bytes(word))
}

/// バイトの境に揃った画素 (1 から 4 バイト) へ生の値の下の `len` バイトを書く。
///
/// # 契約
/// - 拒む: `len` が 1 から 4 でないか、バイト列が足りなければ `None` (何も書かない) @test(pixels_read_and_write_their_bytes)
/// - 後: 範囲のバイトだけに、値の下の `len` バイトを書く @test(pixels_read_and_write_their_bytes)
/// - 変える: bytes
///
/// 篩型で絞らない: 位置と長さはどの値でも (届かなければ None — パニックしない)
#[flux_rs::spec(fn(&mut [u8], Span<usize>, u32) -> Option<()>)]
pub fn write_le(bytes: &mut [u8], Span { start: at, len }: Span<usize>, raw: u32) -> Option<()> {
    if !(1..=4).contains(&len) {
        return None;
    }
    let word = raw.to_le_bytes();
    bytes.get_mut(at..at.checked_add(len)?)?.copy_from_slice(word.get(..len)?);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::{read_le, write_le, Channels, Masks, Span, Widen};

    const fn channels(red: u32, green: u32, blue: u32) -> Channels {
        Channels { red, green, blue }
    }

    #[test]
    fn masks_from_words_take_contiguous_fields() {
        let ten = Masks::from_words([0x3FF0_0000, 0x000F_FC00, 0x0000_03FF]).expect("10 ビットのマスク");
        assert_eq!(ten.unpack(0x3FF0_0000 | (0x200 << 10) | 0x3, Widen::Repeat), [0xFF, 0x80, 0x00]);
        assert_eq!(Masks::from_words([0xF800, 0x07E0, 0x001F]), Some(Masks::RGB565));
        assert_eq!(Masks::from_words([0, 0x07E0, 0x001F]), None);
        assert_eq!(Masks::from_words([0xF000, 0x07E0, 0x001F]), None);
        assert_eq!(Masks::from_words([0xF900, 0x07E0, 0x001F]), None);
        assert_eq!(Masks::from_words([0xFC00, 0x07E0, 0x001F]), None);
    }

    #[test]
    fn masks_pack_and_unpack_each_channel() {
        assert_eq!(Masks::RGB565.pack(channels(240, 18, 90)), (30 << 11) | (4 << 5) | 0x0B);
        assert_eq!(Masks::RGB555.pack(channels(255, 255, 255)), 0x7FFF);
        assert_eq!(Masks::RGB888.pack(channels(0x12, 0x34, 0x56)), 0x0012_3456);
        assert_eq!(Masks::RGB565.unpack(0xFFFF, Widen::Repeat), [255, 255, 255]);
        assert_eq!(Masks::RGB565.unpack(0xFFFF, Widen::Zero), [248, 252, 248]);
        assert_eq!(Masks::RGB555.unpack(0x8000 | (1 << 10), Widen::Repeat), [8, 0, 0]);
        assert_eq!(Masks::RGB888.unpack(0xAB12_3456, Widen::Repeat), [0x12, 0x34, 0x56]);
        assert_eq!(Masks::RGB565.words(), [0xF800, 0x07E0, 0x001F]);
        assert_eq!(Masks::RGB565.limits(), [31, 63, 31]);
        assert_eq!(Masks::RGB555.limits(), [31, 31, 31]);
        assert_eq!(Masks::RGB888.limits(), [255, 255, 255]);
        assert_eq!(Masks::RGB565.join(channels(31, 0, 1)), 0xF801);
        assert_eq!(Masks::RGB565.join(channels(32, 64, 32)), 0);
        assert_eq!(Masks::RGB888.join(channels(0x12, 0x34, 0x56)), 0x0012_3456);
        assert_eq!(Masks::RGB565.bitfields(), [0x00, 0xF8, 0, 0, 0xE0, 0x07, 0, 0, 0x1F, 0, 0, 0]);
        for masks in [Masks::RGB565, Masks::RGB555, Masks::RGB888] {
            for value in 0u32..=255 {
                let [red, green, blue] = masks.unpack(masks.pack(channels(value, value, value)), Widen::Repeat);
                // 広げてからもう一度詰めると同じ生の値 (上のビットは保たれる)
                assert_eq!(masks.pack(channels(u32::from(red), u32::from(green), u32::from(blue))), masks.pack(channels(value, value, value)));
                let [red, ..] = masks.unpack(masks.pack(channels(value, 0, 0)), Widen::Zero);
                assert!(u32::from(red) <= value && value.saturating_sub(u32::from(red)) < 8);
            }
        }
    }

    #[test]
    fn pixels_read_and_write_their_bytes() {
        let mut bytes = [0xEEu8; 6];
        assert_eq!(write_le(&mut bytes, Span { start: 1, len: 3 }, 0xAA11_2233), Some(()));
        assert_eq!(bytes, [0xEE, 0x33, 0x22, 0x11, 0xEE, 0xEE]);
        assert_eq!(read_le(&bytes, Span { start: 1, len: 3 }), Some(0x0011_2233));
        assert_eq!(read_le(&bytes, Span { start: 2, len: 4 }), Some(0xEEEE_1122));
        assert_eq!(read_le(&bytes, Span { start: 3, len: 4 }), None);
        assert_eq!(read_le(&bytes, Span { start: 0, len: 0 }), None);
        assert_eq!(read_le(&bytes, Span { start: 0, len: 5 }), None);
        assert_eq!(write_le(&mut bytes, Span { start: 5, len: 2 }, 0), None);
        assert_eq!(bytes, [0xEE, 0x33, 0x22, 0x11, 0xEE, 0xEE]);
    }
}
