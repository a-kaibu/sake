//! 色空間の変換 (D2D1ConvertColorSpace) の規則。Windows 実機の出力 (guest/d2dmath.golden) の全てのビットと照らして決めた。

use super::single::Single;

/// D2D1_COLOR_F (赤、緑、青、不透明度)。
pub(super) type Color = [Single; 4];

/// 色の変換の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// 同じ色空間 (色はそのまま)。
    Same,
    /// sRGB から scRGB (線形) へ。
    Decode,
    /// scRGB (線形) から sRGB へ。
    Encode,
}

impl Route {
    /// 番号 `from` の色空間 (D2D1_COLOR_SPACE) から番号 `to` の色空間への向き。
    ///
    /// # 契約
    /// - 拒む: 一方でも sRGB (1) でも scRGB (2) でもなければ (D2D1_COLOR_SPACE_CUSTOM と列挙の外) `None`
    /// - 後: 変換の向き @kani(d2d_color_routes)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる
    #[flux_rs::spec(fn(u32, u32) -> Option<Route>)]
    pub(super) const fn between(from: u32, to: u32) -> Option<Route> {
        match (from, to) {
            (1, 1) | (2, 2) => Some(Route::Same),
            (1, 2) => Some(Route::Decode),
            (2, 1) => Some(Route::Encode),
            (0 | 3.., _) | (_, 0 | 3..) => None,
        }
    }
}

/// 変換の前に 0 から 1 に収めた値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Level {
    /// 端 (0 か 1)。どちらの色空間でも同じ値。
    End(Single),
    /// 0 より大きく 1 より小さい値。曲線で変換する。
    Inside(Single),
}

/// 0 から 1 に収めた値 (NaN は 0)。
///
/// # 契約
/// - 後: 0 より大きく 1 より小さい値はそのまま [`Level::Inside`]、1 以上は 1、他は 0 の [`Level::End`] @kani(d2d_channel_is_clamped)
#[flux_rs::spec(fn(Single) -> Level)]
pub(super) fn clamped(value: Single) -> Level {
    if !Single::ZERO.below(value) {
        Level::End(Single::ZERO)
    } else if value.below(Single::ONE) {
        Level::Inside(value)
    } else {
        Level::End(Single::ONE)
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
/// - 後: 0.0031308 までは 12.92 を掛けた値、他は 1.055 に 1 / 2.4 乗を掛けて 0.055 を引いた値 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single) -> Single)]
fn encoded(value: Single) -> Single {
    if Single::of(0.003_130_8).below(value) {
        Single::of(1.055).times(value.power(Single::of(1.0 / 2.4))).minus(Single::of(0.055))
    } else {
        value.times(Single::of(12.92))
    }
}

/// 色の値一つ `value` を、向き `route` で変換した値。
///
/// # 契約
/// - 後: 同じ色空間ならそのまま。違えば 0 から 1 に収めて曲線で変換し、0 と 1 は 0 と 1 のまま @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single, Route) -> Single)]
fn channel(value: Single, route: Route) -> Single {
    match (route, clamped(value)) {
        (Route::Same, Level::End(_) | Level::Inside(_)) => value,
        (Route::Decode | Route::Encode, Level::End(end)) => end,
        (Route::Decode, Level::Inside(value)) => linear(value),
        (Route::Encode, Level::Inside(value)) => encoded(value),
    }
}

/// D2D1ConvertColorSpace: 向き `route` で変換した色。
///
/// # 契約
/// - 後: 色の三つを [`channel`] で変換し、不透明度はそのまま @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Route, [Single; 4]) -> [Single; 4])]
pub(super) fn converted(route: Route, [red, green, blue, alpha]: Color) -> Color {
    [channel(red, route), channel(green, route), channel(blue, route), alpha]
}
