//! 描画の設定 (IDWriteRenderingParams から IDWriteRenderingParams3) の値の範囲と、機械の既定の値と、値を読む方法。

use sake_save::Save;
use super::cases::DwriteCase;
use super::held::kind_at;
use super::object::Kind;
use super::{Dwrite, real};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;

/// 描画の方法の並び。IDWriteFactory3 の方法だけが新しい並びで受ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Modes {
    /// DWRITE_RENDERING_MODE (0 から 6)。
    Old,
    /// DWRITE_RENDERING_MODE1 (0 から 7)。
    New,
}

/// 描画の設定の値。小数は語のまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Params {
    /// ガンマ。
    #[save(1)]
    pub(super) gamma: u32,
    /// 強めるコントラスト。
    #[save(2)]
    pub(super) contrast: u32,
    /// 灰色の滑らかさのコントラスト。
    #[save(3)]
    pub(super) gray: u32,
    /// ClearType の強さ。
    #[save(4)]
    pub(super) level: u32,
    /// 画素の並び (DWRITE_PIXEL_GEOMETRY)。
    #[save(5)]
    pub(super) geometry: u32,
    /// 描画の方法 (DWRITE_RENDERING_MODE1)。
    #[save(6)]
    pub(super) mode: u32,
    /// 格子への合わせ方 (DWRITE_GRID_FIT_MODE)。
    #[save(7)]
    pub(super) fit: u32,
}

/// 読む方法が返す値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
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
pub(super) const MACHINE: Params = Params { gamma: 0x3FE6_6666, contrast: 0x3F00_0000, gray: real::ONE, level: real::ONE, geometry: 1, mode: 0, fit: 0 };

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
    pub(super) const fn accepted(self, modes: Modes) -> bool {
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
    ///
    /// 篩型で絞らない: 方法の範囲は [`Params::accepted`] が作るときに確かめる
    pub(super) const fn old_mode(self) -> u32 {
        if self.mode == DOWNSAMPLED { SYMMETRIC } else { self.mode }
    }

    /// 読む方法の答え。
    ///
    /// # 契約
    /// - 後: 小数の四つは作ったときの語を ST(0) で、番号は EAX で返す。古い並びの方法だけは [`Params::old_mode`] @kani(dwrite_params_answers) @test(sake::guests dwparams::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値の範囲は [`Params::accepted`] が作るときに確かめる
    pub(super) const fn shown(self, shown: Shown) -> Reply {
        match shown {
            Shown::Gamma => Reply::ReturnSingle(self.gamma),
            Shown::Contrast => Reply::ReturnSingle(self.contrast),
            Shown::Gray => Reply::ReturnSingle(self.gray),
            Shown::Level => Reply::ReturnSingle(self.level),
            Shown::Geometry => Reply::Return(self.geometry),
            Shown::OldMode => Reply::Return(self.old_mode()),
            Shown::Mode => Reply::Return(self.mode),
            Shown::Fit => Reply::Return(self.fit),
        }
    }
}

/// ポインタ `this` の描画の設定。
///
/// # 契約
/// - 拒む: 描画の設定のポインタでなければ `End`
/// - 後: 作ったときの値 @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn params(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<Params, End> {
    let Kind::Params(params) = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(*params)
}

/// IDWriteRenderingParams::GetGamma。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら `End`
/// - 後: ガンマ (小数) @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_gamma(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(params(ctx, "IDWriteRenderingParams::GetGamma", this.0)?.shown(Shown::Gamma))
}

/// IDWriteRenderingParams::GetEnhancedContrast。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら `End`
/// - 後: 強めるコントラスト (小数) @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_enhanced_contrast(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(params(ctx, "IDWriteRenderingParams::GetEnhancedContrast", this.0)?.shown(Shown::Contrast))
}

/// IDWriteRenderingParams::GetClearTypeLevel。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら `End`
/// - 後: ClearType の強さ (小数) @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_clear_type_level(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(params(ctx, "IDWriteRenderingParams::GetClearTypeLevel", this.0)?.shown(Shown::Level))
}

/// IDWriteRenderingParams::GetPixelGeometry。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら `End`
/// - 後: 画素の並び @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_pixel_geometry(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(params(ctx, "IDWriteRenderingParams::GetPixelGeometry", this.0)?.shown(Shown::Geometry))
}

/// IDWriteRenderingParams::GetRenderingMode。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら `End`
/// - 後: 古い並びの描画の方法 ([`Params::old_mode`]) @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_rendering_mode(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(params(ctx, "IDWriteRenderingParams::GetRenderingMode", this.0)?.shown(Shown::OldMode))
}

/// IDWriteRenderingParams::GetGrayscaleEnhancedContrast。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら `End`
/// - 後: 灰色の滑らかさのコントラスト (小数) @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_grayscale_enhanced_contrast(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(params(ctx, "IDWriteRenderingParams::GetGrayscaleEnhancedContrast", this.0)?.shown(Shown::Gray))
}

/// IDWriteRenderingParams::GetGridFitMode。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら `End`
/// - 後: 格子への合わせ方 @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_grid_fit_mode(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(params(ctx, "IDWriteRenderingParams::GetGridFitMode", this.0)?.shown(Shown::Fit))
}

/// IDWriteRenderingParams::GetRenderingMode1。
///
/// # 契約
/// - 拒む: 描画の設定でないポインタなら `End`
/// - 後: 新しい並びの描画の方法 @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_rendering_mode_1(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(params(ctx, "IDWriteRenderingParams::GetRenderingMode1", this.0)?.shown(Shown::Mode))
}
