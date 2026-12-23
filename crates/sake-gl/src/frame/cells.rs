//! 描く先の画素の値の置き方: 色の成分と、色の番号 (guest/gldib.c、Windows 実機)。
//!
//! 番号の形式でも、24 ビットより多い面と 16 ビットの面には、DC の論理パレットの色が置かれる。

use crate::format::{Color, Format, Kind};
use crate::number::{index, octet};

/// 画素の値の中の、色の成分の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channels {
    /// 赤・緑・青の (ビット数, 位置)。
    rgb: [(u8, u8); 3],
    /// 4 ビットの面か (黒でない色は 16 色の表の明るい半分)。
    bright: bool,
}

/// 画素の値の、色のビット。32 ビットの画素の上の 8 ビットは色でない。
const COLOR: u32 = 0x00ff_ffff;

/// `bits` ビットの最も大きい値。
///
/// # 契約
/// - 後: 2 の `bits` 乗より 1 小さい値。8 を超えるビットは 8 と同じ @test(colors_are_packed_as_in_the_dib)
///
/// 篩型で絞らない: ビット数は形式の表が決める
#[must_use]
#[flux_rs::spec(fn(u8) -> u8)]
pub const fn largest(bits: u8) -> u8 {
    match bits {
        0 => 0,
        1..8 => u8::MAX >> 8u8.saturating_sub(bits),
        8.. => u8::MAX,
    }
}

impl Channels {
    /// 形式 `format` の置き方。
    ///
    /// # 契約
    /// - 後: 形式の表の赤・緑・青 @test(colors_are_packed_as_in_the_dib)
    #[must_use]
    pub const fn new(format: Format) -> Channels {
        Channels { rgb: format.channels(), bright: matches!(format.color, Color::Bits4) }
    }

    /// 5-6-5 の 16 ビットの画素の置き方。
    ///
    /// # 契約
    /// - 後: 赤が上の 5 ビット、緑が 6 ビット、青が下の 5 ビット @test(colors_are_packed_as_in_the_dib)
    const SIX: Channels = Channels { rgb: [(5, 11), (6, 5), (5, 0)], bright: false };

    /// 成分のビット数。
    ///
    /// # 契約
    /// - 後: 赤・緑・青の順 @test(colors_are_packed_as_in_the_dib)
    ///
    /// 篩型で絞らない: ビット数は形式の表が決める
    #[must_use]
    #[flux_rs::spec(fn(Self) -> [u8; 3])]
    pub const fn bits(self) -> [u8; 3] {
        let [(red, _), (green, _), (blue, _)] = self.rgb;
        [red, green, blue]
    }

    /// 成分 `rgb` の画素の値。
    ///
    /// # 契約
    /// - 後: 成分を位置へ置いた値。4 ビットの面の黒でない色は 8 を足す @test(colors_are_packed_as_in_the_dib)
    ///
    /// 篩型で絞らない: 成分は形式のビット数に収まる値だけを渡す
    #[must_use]
    #[flux_rs::spec(fn(Self, [u8; 3]) -> u32)]
    pub fn pack(self, rgb: [u8; 3]) -> u32 {
        let value = self.rgb.iter().zip(rgb).fold(0, |value, ((_, place), channel)| value | u32::from(channel) << (place & 31));
        if self.bright && value != 0 { value | 8 } else { value }
    }

    /// 画素の値 `raw` の成分。
    ///
    /// # 契約
    /// - 後: 赤・緑・青の順の、形式のビット数の値。4 ビットの面の暗い 8 色は、どれも黒 @test(colors_are_packed_as_in_the_dib)
    ///
    /// 篩型で絞らない: どの画素の値でも
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> [u8; 3])]
    pub fn unpack(self, raw: u32) -> [u8; 3] {
        // 16 色の表の暗い半分の成分 (0x80 と 0xc0) は、1 ビットに切り捨てると 0。
        if self.bright && raw & 8 == 0 {
            return [0; 3];
        }
        self.rgb.map(|(bits, place)| {
            let [low, ..] = (raw >> (place & 31)).to_le_bytes();
            low & largest(bits)
        })
    }
}

/// 描く先の画素の値の置き方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cells {
    /// 色の成分。
    channels: Channels,
    /// 番号ごとの画素の値。番号のまま置く面なら空。
    colors: Vec<u32>,
}

impl Cells {
    /// 形式 `format` の、描く先の置き方。`six` は 16 ビットの画素が 5-6-5 か、`palette` は DC の論理パレットの赤・緑・青。
    ///
    /// # 契約
    /// - 後: 番号の形式の 16 ビット以上の面では、パレットの色を面のビット数に切り捨てた値を置く @test(indexes_become_palette_colors)
    ///
    /// 篩型で絞らない: パレットの数はどれでも
    #[must_use]
    #[flux_rs::spec(fn(Format, bool, &[[u8; 3]]) -> Cells)]
    pub fn new(format: Format, six: bool, palette: &[[u8; 3]]) -> Cells {
        let channels = if six && matches!(format.color, Color::Bits16) { Channels::SIX } else { Channels::new(format) };
        let translated = match (format.kind, format.color) {
            (Kind::Index, Color::Bits32 | Color::Bits24 | Color::Bits16) => palette,
            (Kind::Index, Color::Bits8 | Color::Bits4) | (Kind::Rgb | Kind::Rgba, _) => &[],
        };
        let [red_most, green_most, blue_most] = channels.bits().map(largest);
        let level = |value: u8, most: u8| octet(u32::from(value).saturating_mul(u32::from(most)) / 255);
        let colors = translated.iter().map(|[red, green, blue]| channels.pack([level(*red, red_most), level(*green, green_most), level(*blue, blue_most)])).collect();
        Cells { channels, colors }
    }

    /// 色の成分の置き方。
    ///
    /// # 契約
    /// - 後: 作ったときのもの @test(indexes_become_palette_colors)
    #[must_use]
    pub const fn channels(&self) -> Channels {
        self.channels
    }

    /// 番号 `value` の画素の値。
    ///
    /// # 契約
    /// - 後: 番号のまま置く面では同じ値、他はパレットの色。パレットに無い番号は 0 @test(indexes_become_palette_colors)
    ///
    /// 篩型で絞らない: どの番号でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub fn encode(&self, value: u32) -> u32 {
        if self.colors.is_empty() { value } else { self.colors.get(index(value)).copied().unwrap_or(0) }
    }

    /// 端数のある番号をディザで消したときの、番号 `value` の画素の値。
    ///
    /// # 契約
    /// - 後: 16 ビットの面では、一つ前の番号の色の上の 8 ビットが下に入る。他は [`Cells::encode`] と同じ @test(uneven_indexes_are_dithered)
    ///
    /// 篩型で絞らない: どの番号でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub fn uneven(&self, value: u32) -> u32 {
        if self.colors.is_empty() { value } else { value.checked_sub(1).map_or(0, |before| self.encode(before) >> 8) }
    }

    /// 画素の値 `raw` の番号。
    ///
    /// # 契約
    /// - 後: 番号のまま置く面では同じ値、他は同じ色の初めの番号 (32 ビットの画素の上の 8 ビットは見ない)。パレットに無い色は 0 @test(indexes_become_palette_colors)
    ///
    /// 篩型で絞らない: どの画素の値でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub fn decode(&self, raw: u32) -> u32 {
        if self.colors.is_empty() {
            return raw;
        }
        (0..).zip(&self.colors).find(|(_, color)| **color == raw & COLOR).map_or(0, |(at, _)| at)
    }
}

#[cfg(test)]
mod tests {
    use super::{Cells, Channels, largest};
    use crate::format::{Format, Number};

    fn format(number: u32) -> Format {
        Number::new(number).unwrap().format()
    }

    #[test]
    fn colors_are_packed_as_in_the_dib() {
        let pack = |number, rgb| Channels::new(format(number)).pack(rgb);
        assert_eq!([pack(1, [1, 2, 3]), pack(19, [31, 1, 2]), pack(25, [7, 1, 3]), pack(31, [1, 0, 1]), pack(31, [0; 3])], [0x0001_0203, 0x7c22, 0xcf, 13, 0]);
        for number in [1, 13, 19, 25, 31] {
            let channels = Channels::new(format(number));
            let most = channels.bits().map(largest);
            assert_eq!(channels.unpack(channels.pack(most)), most);
        }
        assert_eq!([Channels::SIX.pack([8, 32, 23]), Channels::new(format(31)).pack([1, 1, 0])], [0x4417, 11]);
        assert_eq!([7, 8, 12].map(|raw| Channels::new(format(31)).unpack(raw)), [[0; 3], [0; 3], [0, 0, 1]]);
        assert_eq!([0, 1, 5, 8].map(largest), [0, 1, 31, 255]);
    }

    #[test]
    fn indexes_become_palette_colors() {
        let palette = [[0; 3], [0x80, 0, 0], [0xa6, 0xca, 0xf0], [0x80, 0, 0]];
        let of = |number, six| Cells::new(format(number), six, &palette);
        assert_eq!([of(9, false), of(17, false), of(23, false), of(23, true), of(29, false)].map(|cells| cells.encode(2)), [0x00a6_caf0, 0x00a6_caf0, 0x531d, 0xa63d, 2]);
        let cells = of(9, false);
        assert_eq!([cells.encode(4), cells.decode(0x1280_0000), cells.decode(0x0080_0001), of(29, false).decode(3)], [0, 1, 0, 3]);
        assert_eq!((of(1, false).encode(2), of(1, true).channels()), (2, Channels::new(format(1))));
    }
}
