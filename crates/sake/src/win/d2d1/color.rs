//! 色空間の変換 (D2D1ConvertColorSpace) の規則。Windows 実機の出力 (guest/d2dmath.golden) の全てのビットと照らして決めた。

use super::single::Single;

/// D2D1_COLOR_F (赤、緑、青、不透明度)。
pub(super) type Color = [Single; 4];

/// 変換できる色空間 (D2D1_COLOR_SPACE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Space {
    /// D2D1_COLOR_SPACE_SRGB (1)。
    Srgb,
    /// D2D1_COLOR_SPACE_SCRGB (2)。
    Scrgb,
}

impl Space {
    /// 番号 `raw` の色空間。
    ///
    /// # 契約
    /// - 拒む: sRGB (1) でも scRGB (2) でもなければ (D2D1_COLOR_SPACE_CUSTOM と列挙の外) `None`
    /// - 後: 番号の色空間 @kani(d2d_other_spaces_are_zero)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる
    #[flux_rs::spec(fn(u32) -> Option<Space>)]
    pub(super) const fn of(raw: u32) -> Option<Space> {
        match raw {
            1 => Some(Space::Srgb),
            2 => Some(Space::Scrgb),
            0 | 3.. => None,
        }
    }
}

/// 0 から 1 に収めた値 (NaN は 0)。
///
/// # 契約
/// - 後: 0 より大きく 1 より小さい値はそのまま、1 以上は 1、他は 0 @kani(d2d_channel_is_clamped)
#[flux_rs::spec(fn(Single) -> Single)]
pub(super) fn clamped(value: Single) -> Single {
    if !Single::ZERO.below(value) {
        Single::ZERO
    } else if value.below(Single::ONE) {
        value
    } else {
        Single::ONE
    }
}

/// sRGB の値 `value` (0 から 1) の線形の値。
///
/// # 契約
/// - 後: 0.04045 までは 12.92 で割った値、それより上は (value + 0.055) / 1.055 の 2.4 乗 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single) -> Single)]
fn linear(value: Single) -> Single {
    if Single::of(0.04045).below(value) {
        value.plus(Single::of(0.055)).over(Single::of(1.055)).power(Single::of(2.4))
    } else {
        value.over(Single::of(12.92))
    }
}

/// 線形の値 `value` (0 から 1) の sRGB の値。
///
/// # 契約
/// - 後: 0.0031308 より小さければ 12.92 を掛けた値、他は 1.055 に 1 / 2.4 乗を掛けて 0.055 を引いた値 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single) -> Single)]
fn encoded(value: Single) -> Single {
    if value.below(Single::of(0.003_130_8)) {
        value.times(Single::of(12.92))
    } else {
        Single::of(1.055).times(value.power(Single::of(1.0 / 2.4))).minus(Single::of(0.055))
    }
}

/// 色の値一つ `value` を、色空間 `from` から `to` へ変換した値。
///
/// # 契約
/// - 後: 同じ色空間ならそのまま。違えば 0 から 1 に収めて曲線で変換し、0 と 1 は 0 と 1 のまま @kani(d2d_channel_is_clamped) @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single, Space, Space) -> Single)]
pub(super) fn channel(value: Single, from: Space, to: Space) -> Single {
    if from == to {
        return value;
    }
    let value = clamped(value);
    if value == Single::ZERO || value == Single::ONE {
        return value;
    }
    match from {
        Space::Srgb => linear(value),
        Space::Scrgb => encoded(value),
    }
}

/// D2D1ConvertColorSpace: 番号 `from` の色空間の色 `color` を、番号 `to` の色空間へ変換した色。
///
/// # 契約
/// - 後: どちらかが sRGB でも scRGB でもなければ全て 0。他は色の三つを [`channel`] で変換し、不透明度はそのまま @kani(d2d_other_spaces_are_zero) @test(sake::guests d2dmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(u32, u32, [Single; 4]) -> [Single; 4])]
pub(super) fn converted(from: u32, to: u32, [red, green, blue, alpha]: Color) -> Color {
    let (Some(from), Some(to)) = (Space::of(from), Space::of(to)) else {
        return [Single::ZERO; 4];
    };
    [channel(red, from, to), channel(green, from, to), channel(blue, from, to), alpha]
}
