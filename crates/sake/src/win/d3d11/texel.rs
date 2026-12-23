//! 色の画素の欄: どの色を、何ビットで、どう書くか。
//!
//! 欄の並びは Direct3D 11 の形の仕様。実機 (guest/d3d11clears.golden) の塗りつぶしと比べてある。

use Channel::{Alpha, Blue, Green, Red};
use Coding::{Half, Sint, Single, Small, Snorm, Srgb, Uint, Unorm, Unused};

/// 色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Channel {
    /// 赤。
    Red,
    /// 緑。
    Green,
    /// 青。
    Blue,
    /// アルファ。
    Alpha,
}

impl Channel {
    /// 四つの値 `values` (赤・緑・青・アルファ) のうちの、この色の値。
    ///
    /// # 契約
    /// - 後: 色の順の番の値 @test(sake::guests d3d11clears::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self, [u32; _]) -> u32)]
    pub(super) const fn of(self, values: [u32; 4]) -> u32 {
        let [red, green, blue, alpha] = values;
        match self {
            Red => red,
            Green => green,
            Blue => blue,
            Alpha => alpha,
        }
    }
}

/// 値の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Coding {
    /// 32 ビットの浮動小数点。
    Single,
    /// 半精度。
    Half,
    /// 符号が無く、5 ビットの指数の浮動小数点。
    Small,
    /// 0 から 1。
    Unorm,
    /// 0 から 1 の、sRGB の曲線。
    Srgb,
    /// -1 から 1。
    Snorm,
    /// 符号の無い整数。
    Uint,
    /// 符号つきの整数。
    Sint,
    /// 塗りつぶしは 0 を書く、使わない欄。
    Unused,
}

/// 画素の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Field {
    /// 色。
    pub(super) channel: Channel,
    /// 書き方。
    pub(super) coding: Coding,
    /// ビット数。
    pub(super) width: u32,
}

impl Field {
    /// 色 `channel` を、書き方 `coding` の `width` ビットで持つ欄。
    ///
    /// # 契約
    /// - 後: 渡した値を持つ欄
    ///
    /// 篩型で絞らない: ビット数はどの値でも (持つだけ)
    #[flux_rs::spec(fn(Channel, Coding, u32) -> Self)]
    const fn new(channel: Channel, coding: Coding, width: u32) -> Self {
        Self { channel, coding, width }
    }
}

/// 形 `format` の画素の欄を、下のビットから。
///
/// # 契約
/// - 拒む: 一色ずつ欄を持つ画素の形でなければ `None`
/// - 後: 幅の和が画素のビット数になる欄の並び @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<&[Field]>)]
pub(super) const fn fields(format: u32) -> Option<&'static [Field]> {
    Some(match format {
        0x02 => const { &[Field::new(Red, Single, 32), Field::new(Green, Single, 32), Field::new(Blue, Single, 32), Field::new(Alpha, Single, 32)] },
        0x03 => const { &[Field::new(Red, Uint, 32), Field::new(Green, Uint, 32), Field::new(Blue, Uint, 32), Field::new(Alpha, Uint, 32)] },
        0x04 => const { &[Field::new(Red, Sint, 32), Field::new(Green, Sint, 32), Field::new(Blue, Sint, 32), Field::new(Alpha, Sint, 32)] },
        0x06 => const { &[Field::new(Red, Single, 32), Field::new(Green, Single, 32), Field::new(Blue, Single, 32)] },
        0x07 => const { &[Field::new(Red, Uint, 32), Field::new(Green, Uint, 32), Field::new(Blue, Uint, 32)] },
        0x08 => const { &[Field::new(Red, Sint, 32), Field::new(Green, Sint, 32), Field::new(Blue, Sint, 32)] },
        0x0A => const { &[Field::new(Red, Half, 16), Field::new(Green, Half, 16), Field::new(Blue, Half, 16), Field::new(Alpha, Half, 16)] },
        0x0B => const { &[Field::new(Red, Unorm, 16), Field::new(Green, Unorm, 16), Field::new(Blue, Unorm, 16), Field::new(Alpha, Unorm, 16)] },
        0x0C => const { &[Field::new(Red, Uint, 16), Field::new(Green, Uint, 16), Field::new(Blue, Uint, 16), Field::new(Alpha, Uint, 16)] },
        0x0D => const { &[Field::new(Red, Snorm, 16), Field::new(Green, Snorm, 16), Field::new(Blue, Snorm, 16), Field::new(Alpha, Snorm, 16)] },
        0x0E => const { &[Field::new(Red, Sint, 16), Field::new(Green, Sint, 16), Field::new(Blue, Sint, 16), Field::new(Alpha, Sint, 16)] },
        0x10 => const { &[Field::new(Red, Single, 32), Field::new(Green, Single, 32)] },
        0x11 => const { &[Field::new(Red, Uint, 32), Field::new(Green, Uint, 32)] },
        0x12 => const { &[Field::new(Red, Sint, 32), Field::new(Green, Sint, 32)] },
        0x18 => const { &[Field::new(Red, Unorm, 10), Field::new(Green, Unorm, 10), Field::new(Blue, Unorm, 10), Field::new(Alpha, Unorm, 2)] },
        0x19 => const { &[Field::new(Red, Uint, 10), Field::new(Green, Uint, 10), Field::new(Blue, Uint, 10), Field::new(Alpha, Uint, 2)] },
        0x1A => const { &[Field::new(Red, Small, 11), Field::new(Green, Small, 11), Field::new(Blue, Small, 10)] },
        0x1C => const { &[Field::new(Red, Unorm, 8), Field::new(Green, Unorm, 8), Field::new(Blue, Unorm, 8), Field::new(Alpha, Unorm, 8)] },
        0x1D => const { &[Field::new(Red, Srgb, 8), Field::new(Green, Srgb, 8), Field::new(Blue, Srgb, 8), Field::new(Alpha, Unorm, 8)] },
        0x1E => const { &[Field::new(Red, Uint, 8), Field::new(Green, Uint, 8), Field::new(Blue, Uint, 8), Field::new(Alpha, Uint, 8)] },
        0x1F => const { &[Field::new(Red, Snorm, 8), Field::new(Green, Snorm, 8), Field::new(Blue, Snorm, 8), Field::new(Alpha, Snorm, 8)] },
        0x20 => const { &[Field::new(Red, Sint, 8), Field::new(Green, Sint, 8), Field::new(Blue, Sint, 8), Field::new(Alpha, Sint, 8)] },
        0x22 => const { &[Field::new(Red, Half, 16), Field::new(Green, Half, 16)] },
        0x23 => const { &[Field::new(Red, Unorm, 16), Field::new(Green, Unorm, 16)] },
        0x24 => const { &[Field::new(Red, Uint, 16), Field::new(Green, Uint, 16)] },
        0x25 => const { &[Field::new(Red, Snorm, 16), Field::new(Green, Snorm, 16)] },
        0x26 => const { &[Field::new(Red, Sint, 16), Field::new(Green, Sint, 16)] },
        0x29 => const { &[Field::new(Red, Single, 32)] },
        0x2A => const { &[Field::new(Red, Uint, 32)] },
        0x2B => const { &[Field::new(Red, Sint, 32)] },
        0x31 => const { &[Field::new(Red, Unorm, 8), Field::new(Green, Unorm, 8)] },
        0x32 => const { &[Field::new(Red, Uint, 8), Field::new(Green, Uint, 8)] },
        0x33 => const { &[Field::new(Red, Snorm, 8), Field::new(Green, Snorm, 8)] },
        0x34 => const { &[Field::new(Red, Sint, 8), Field::new(Green, Sint, 8)] },
        0x36 => const { &[Field::new(Red, Half, 16)] },
        0x38 => const { &[Field::new(Red, Unorm, 16)] },
        0x39 => const { &[Field::new(Red, Uint, 16)] },
        0x3A => const { &[Field::new(Red, Snorm, 16)] },
        0x3B => const { &[Field::new(Red, Sint, 16)] },
        0x3D => const { &[Field::new(Red, Unorm, 8)] },
        0x3E => const { &[Field::new(Red, Uint, 8)] },
        0x3F => const { &[Field::new(Red, Snorm, 8)] },
        0x40 => const { &[Field::new(Red, Sint, 8)] },
        0x41 => const { &[Field::new(Alpha, Unorm, 8)] },
        0x55 => const { &[Field::new(Blue, Unorm, 5), Field::new(Green, Unorm, 6), Field::new(Red, Unorm, 5)] },
        0x56 => const { &[Field::new(Blue, Unorm, 5), Field::new(Green, Unorm, 5), Field::new(Red, Unorm, 5), Field::new(Alpha, Unorm, 1)] },
        0x57 | 0x58 => const { &[Field::new(Blue, Unorm, 8), Field::new(Green, Unorm, 8), Field::new(Red, Unorm, 8), Field::new(Alpha, Unorm, 8)] },
        0x5B => const { &[Field::new(Blue, Srgb, 8), Field::new(Green, Srgb, 8), Field::new(Red, Srgb, 8), Field::new(Alpha, Unorm, 8)] },
        0x5D => const { &[Field::new(Blue, Srgb, 8), Field::new(Green, Srgb, 8), Field::new(Red, Srgb, 8), Field::new(Alpha, Unused, 8)] },
        0x73 => const { &[Field::new(Blue, Unorm, 4), Field::new(Green, Unorm, 4), Field::new(Red, Unorm, 4), Field::new(Alpha, Unorm, 4)] },
        _ => return None,
    })
}

/// 欄 `fields` の画素のバイト数。
///
/// # 契約
/// - 後: 幅の和を 8 で割った数 @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (足すだけ)
#[flux_rs::spec(fn(&[Field]) -> usize)]
pub(super) fn bytes(fields: &[Field]) -> usize {
    crate::guest::host_len(fields.iter().map(|field| field.width).fold(0, u32::saturating_add) >> 3)
}

/// 形 `format` は整数の画素の形か。
///
/// # 契約
/// - 後: 欄が整数の書き方の形だけ真 @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) fn integral(format: u32) -> bool {
    fields(format).is_some_and(|fields| fields.iter().any(|field| matches!(field.coding, Uint | Sint)))
}
