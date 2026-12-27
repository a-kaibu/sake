//! 描画の設定 (IDWriteRenderingParams から IDWriteRenderingParams3) の値の範囲と、機械の既定の値と、値を読む方法。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt};

use crate::cases::DwriteCase;
use crate::real;

/// 描画の方法の並び。IDWriteFactory3 の方法だけが新しい並びで受ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modes {
    /// DWRITE_RENDERING_MODE (0 から 6)。
    Old,
    /// DWRITE_RENDERING_MODE1 (0 から 7)。
    New,
}

/// 描画の設定の値。小数は語のまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Params {
    /// ガンマ。
    pub gamma: u32,
    /// 強めるコントラスト。
    pub contrast: u32,
    /// 灰色の滑らかさのコントラスト。
    pub gray: u32,
    /// ClearType の強さ。
    pub level: u32,
    /// 画素の並び (DWRITE_PIXEL_GEOMETRY)。
    pub geometry: u32,
    /// 描画の方法 (DWRITE_RENDERING_MODE1)。
    pub mode: u32,
    /// 格子への合わせ方 (DWRITE_GRID_FIT_MODE)。
    pub fit: u32,
}

/// 読む方法が返す値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// ガンマ (小数)。
    Gamma,
    /// 強めるコントラスト (小数)。
    Contrast,
    /// 灰色の滑らかさのコントラスト (小数)。
    Gray,
    /// ClearType の強さ (小数)。
    Level,
    /// 画素の並び。
    Geometry,
    /// 古い並びの描画の方法。
    OldMode,
    /// 新しい並びの描画の方法。
    Mode,
    /// 格子への合わせ方。
    Fit,
}

/// 機械の既定の値 (Windows 実機 guest/dwparams.golden の default・monitor: ガンマ 1.8、コントラスト 0.5、ClearType 1.0、RGB の並び)。
pub const MACHINE: Params = Params { gamma: 0x3FE6_6666, contrast: 0x3F00_0000, gray: real::ONE, level: real::ONE, geometry: 1, mode: 0, fit: 0 };

/// DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC_DOWNSAMPLED。
const DOWNSAMPLED: u32 = 7;
/// 古い並び (DWRITE_RENDERING_MODE) の最後の値 (OUTLINE)。
const OLD_LAST: u32 = 6;
/// DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC。
const SYMMETRIC: u32 = 5;

impl Params {
    /// 受ける値の組か。
    ///
    /// # 契約
    /// - 後: ガンマが 0 より大きく 256 以下、コントラスト二つと強さが 0 以上、画素の並びと合わせ方が 2 以下、方法が古い並びなら 6 以下、新しい並びなら 7 以下のときだけ真 @kani(dwrite_params_ranges) @test(sake::guests dwparams::the_default_host_matches_windows)
    #[must_use]
    pub const fn accepted(self, modes: Modes) -> bool {
        let last = match modes {
            Modes::Old => OLD_LAST,
            Modes::New => DOWNSAMPLED,
        };
        real::gamma(self.gamma)
            && real::not_negative(self.contrast)
            && real::not_negative(self.gray)
            && real::not_negative(self.level)
            && self.geometry <= 2
            && self.mode <= last
            && self.fit <= 2
    }

    /// 古い並びの描画の方法 (GetRenderingMode)。
    ///
    /// # 契約
    /// - 後: 間引く方法 (7) は 5、他は同じ番号 @kani(dwrite_params_ranges) @test(sake::guests dwparams::the_default_host_matches_windows)
    #[must_use]
    pub const fn old_mode(self) -> u32 {
        if self.mode == DOWNSAMPLED { SYMMETRIC } else { self.mode }
    }

    /// 読む方法の答え。
    ///
    /// # 契約
    /// - 後: 小数の四つは作ったときの語を ST(0) で、番号は EAX で返す。古い並びの方法だけは [`Params::old_mode`] @kani(dwrite_params_answers) @test(sake::guests dwparams::the_default_host_matches_windows)
    #[must_use]
    pub const fn shown(self, shown: Shown) -> Answer {
        match shown {
            Shown::Gamma => Answer::single(self.gamma),
            Shown::Contrast => Answer::single(self.contrast),
            Shown::Gray => Answer::single(self.gray),
            Shown::Level => Answer::single(self.level),
            Shown::Geometry => Answer::new(self.geometry),
            Shown::OldMode => Answer::new(self.old_mode()),
            Shown::Mode => Answer::new(self.mode),
            Shown::Fit => Answer::new(self.fit),
        }
    }
}

/// オブジェクトの表の、描画の設定の引き方。
pub trait Table {
    /// ポインタ `this` の描画の設定。描画の設定のポインタでなければ `None`。
    fn params(&self, this: ComObject) -> Option<Params>;
}

/// 読む方法が借りる、オブジェクトの表。
#[derive(Clone, Copy)]
pub struct Rendering<'a>(pub &'a dyn Table);

/// 読む方法 `shown` の答え。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら扱わない使い方
/// - 後: 作ったときの値 @test(tests::the_getters_answer_from_the_table)
fn answer(table: &dyn Table, this: ComObject, shown: Shown) -> Result<Answer, Halt> {
    let params = table.params(this).ok_or(Halt::Refused(DwriteCase::NotObject.into()))?;
    Ok(params.shown(shown))
}

/// IDWriteRenderingParams::GetGamma。
///
/// # Errors
/// 描画の設定でないポインタ。
///
/// # 契約
/// - 後: ガンマ (小数) @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwparams::the_default_host_matches_windows)
pub fn get_gamma(table: Rendering<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Gamma)
}

/// IDWriteRenderingParams::GetEnhancedContrast。
///
/// # Errors
/// 描画の設定でないポインタ。
///
/// # 契約
/// - 後: 強めるコントラスト (小数) @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwparams::the_default_host_matches_windows)
pub fn get_enhanced_contrast(table: Rendering<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Contrast)
}

/// IDWriteRenderingParams::GetClearTypeLevel。
///
/// # Errors
/// 描画の設定でないポインタ。
///
/// # 契約
/// - 後: ClearType の強さ (小数) @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwparams::the_default_host_matches_windows)
pub fn get_clear_type_level(table: Rendering<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Level)
}

/// IDWriteRenderingParams::GetPixelGeometry。
///
/// # Errors
/// 描画の設定でないポインタ。
///
/// # 契約
/// - 後: 画素の並び @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwparams::the_default_host_matches_windows)
pub fn get_pixel_geometry(table: Rendering<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Geometry)
}

/// IDWriteRenderingParams::GetRenderingMode。
///
/// # Errors
/// 描画の設定でないポインタ。
///
/// # 契約
/// - 後: 古い並びの描画の方法 ([`Params::old_mode`]) @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwparams::the_default_host_matches_windows)
pub fn get_rendering_mode(table: Rendering<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::OldMode)
}

/// IDWriteRenderingParams::GetGrayscaleEnhancedContrast。
///
/// # Errors
/// 描画の設定でないポインタ。
///
/// # 契約
/// - 後: 灰色の滑らかさのコントラスト (小数) @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwparams::the_default_host_matches_windows)
pub fn get_grayscale_enhanced_contrast(table: Rendering<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Gray)
}

/// IDWriteRenderingParams::GetGridFitMode。
///
/// # Errors
/// 描画の設定でないポインタ。
///
/// # 契約
/// - 後: 格子への合わせ方 @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwparams::the_default_host_matches_windows)
pub fn get_grid_fit_mode(table: Rendering<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Fit)
}

/// IDWriteRenderingParams::GetRenderingMode1。
///
/// # Errors
/// 描画の設定でないポインタ。
///
/// # 契約
/// - 後: 新しい並びの描画の方法 @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwparams::the_default_host_matches_windows)
pub fn get_rendering_mode_1(table: Rendering<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Mode)
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
