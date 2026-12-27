//! 光の色の倍率。

use super::*;

/// 色の成分の倍率: 形式の成分の最も大きい値。無いアルファは 8 ビットとして扱う。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scales(pub(super) [f32; 4]);

impl Scales {
    /// 色の番号の形式の倍率。
    pub const ONE: Scales = Scales([1.0; 4]);

    /// 成分が 8 ビットずつの形式の倍率。
    #[cfg(test)]
    pub(crate) const EIGHT: Scales = Scales([255.0; 4]);

    /// 形式 `format` の倍率。
    ///
    /// # 契約
    /// - 後: 赤・緑・青・アルファの `2^ビット数 - 1`。色の番号の形式は 1 @test(emission_is_kept_in_the_channels_scale) @test(sake::guests glcalc::the_default_host_matches_windows)
    #[must_use]
    pub fn new(format: Format) -> Scales {
        if matches!(format.kind, Kind::Index) {
            return Scales::ONE;
        }
        let [(red, _), (green, _), (blue, _)] = format.channels();
        let alpha = if format.alpha_bits() == 0 { 8 } else { format.alpha_bits() };
        Scales([red, green, blue, alpha].map(|bits| f32::from(u8::MAX.unbounded_shr(u8::BITS.saturating_sub(u32::from(bits))))))
    }

    /// 成分ごとの倍率。
    ///
    /// # 契約
    /// - 後: 赤・緑・青・アルファの倍率 @test(emission_is_kept_in_the_channels_scale)
    #[must_use]
    pub const fn get(self) -> [f32; 4] {
        self.0
    }

    /// 形式 `format` の、描く画素の色の倍率。
    ///
    /// # 契約
    /// - 後: [`Scales::new`] と同じで、無いアルファだけは赤と同じ @test(emission_is_kept_in_the_channels_scale)
    #[must_use]
    pub fn drawn(format: Format) -> Scales {
        let Scales([red, green, blue, alpha]) = Scales::new(format);
        Scales([red, green, blue, if format.alpha_bits() == 0 { red } else { alpha }])
    }

    /// 色を成分の倍率に掛け、逆数を掛けて戻した値 (光の色・場面の環境光・放射・霧の色はこの形で覚える)。
    ///
    /// # 契約
    /// - 後: 成分ごとの `(v * 倍率) * (1 / 倍率)` @test(emission_is_kept_in_the_channels_scale)
    #[must_use]
    pub(crate) fn round_trip(self, color: [f32; 4]) -> [f32; 4] {
        let Scales([a, b, c, d]) = self;
        let [red, green, blue, alpha] = color;
        let one = |value: f32, scale: f32| (value * scale) * scale.recip();
        [one(red, a), one(green, b), one(blue, c), one(alpha, d)]
    }
}

/// 成分の倍率を掛けて使う色。Windows は倍率を掛けた値だけを覚えるので、読む値は計算に使う値と違う。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(transparent)]
pub struct Glow(pub(super) [f32; 4]);

impl Glow {
    /// 渡された色 `color`。
    ///
    /// # 契約
    /// - 後: [`Glow::scaled`] は `color` の倍 @test(emission_is_kept_in_the_channels_scale)
    #[must_use]
    pub const fn new(color: [f32; 4]) -> Glow {
        Glow(color)
    }

    /// 倍率 `scales` を掛けた、計算に使う色。
    ///
    /// # 契約
    /// - 後: 成分ごとの積 @test(emission_is_kept_in_the_channels_scale)
    #[must_use]
    pub const fn scaled(self, scales: Scales) -> [f32; 4] {
        let (Glow([red, green, blue, alpha]), Scales([a, b, c, d])) = (self, scales);
        [red * a, green * b, blue * c, alpha * d]
    }

    /// glGet で読める色。
    ///
    /// # 契約
    /// - 後: 倍率を往復させた色 @test(emission_is_kept_in_the_channels_scale)
    #[must_use]
    pub fn shown(self, scales: Scales) -> [f32; 4] {
        scales.round_trip(self.0)
    }
}
