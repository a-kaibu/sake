//! uxtheme の、名前の無いダークモードの関数 (序数 104・106・132・135・136)。Windows 実機 (CI) の答えは guest/uxdark.golden。
//! どれも最後のエラーを変えない。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::ValueType;
use sake::win::ctx::Ctx;
use sake_save::Save;

use crate::uxtheme::Uxtheme;
use crate::uxtheme::cases::UxthemeCase;

/// ダークモードの関数 (序数の名前は sake の `ORDINALS`)。
pub static APIS: [Api; 5] = [
    api!(Uxtheme, "RefreshImmersiveColorPolicyState", portable refresh_immersive_color_policy_state),
    api!(Uxtheme, "GetIsImmersiveColorUsingHighContrast", get_is_immersive_color_using_high_contrast),
    api!(Uxtheme, "ShouldAppsUseDarkMode", portable should_apps_use_dark_mode),
    api!(Uxtheme, "SetPreferredAppMode", portable set_preferred_app_mode),
    api!(Uxtheme, "FlushMenuThemes", portable flush_menu_themes),
];

/// プロセスの暗い色の指定 (PreferredAppMode)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(crate) enum PreferredAppMode {
    /// 指定しない (システムの設定は明るい色)。
    #[default]
    #[save(1)]
    Default,
    /// システムの設定が暗ければ暗くする。
    #[save(2)]
    AllowDark,
    /// 暗くする。
    #[save(3)]
    ForceDark,
    /// 明るくする。
    #[save(4)]
    ForceLight,
}

impl PreferredAppMode {
    /// 引数の値の指定。測っていない値は `None`。
    ///
    /// # 契約
    /// - 後: 0..=3 の指定 @test(sake::guests uxdark::the_default_host_matches_windows)
    const fn from_value(value: u32) -> Option<PreferredAppMode> {
        match value {
            0 => Some(PreferredAppMode::Default),
            1 => Some(PreferredAppMode::AllowDark),
            2 => Some(PreferredAppMode::ForceDark),
            3 => Some(PreferredAppMode::ForceLight),
            _ => None,
        }
    }

    /// 返り値の値。
    ///
    /// # 契約
    /// - 後: [`PreferredAppMode::from_value`] の逆 @test(sake::guests uxdark::the_default_host_matches_windows)
    const fn value(self) -> u32 {
        match self {
            PreferredAppMode::Default => 0,
            PreferredAppMode::AllowDark => 1,
            PreferredAppMode::ForceDark => 2,
            PreferredAppMode::ForceLight => 3,
        }
    }
}

/// テーマを初期化する関数 (序数 104・106) を呼んだ。その後の最初の IsAppThemed は TRUE (guest/uxdark.golden の after)。
/// ほかの uxtheme の関数を先に呼んでいれば、測っていないので [`Uxtheme::other_asked`] の決まりのまま。
///
/// # 契約
/// - 後: 他の関数を呼んでいなければ IsAppThemed を呼んだことにする @test(sake::guests uxdark::the_default_host_matches_windows)
/// - 変える: state
///
/// 篩型で絞らない: 真偽を書くだけ
const fn initialize_themes(state: &mut Uxtheme) {
    if !state.other_asked {
        state.app_asked = true;
    }
}

/// `SetPreferredAppMode(指定)`。
///
/// # 契約
/// - 拒む: 0..=3 の外の指定は `Unsupported`
/// - 後: 前の指定を返して新しい指定にする @test(sake::guests uxdark::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (ValueType,)) -> Result<Reply, End>)]
fn set_preferred_app_mode(ctx: &mut Ctx<'_, '_, Uxtheme>, (value,): (ValueType,)) -> Result<Reply, End> {
    let mode = PreferredAppMode::from_value(value.0).ok_or_else(|| unsupported("SetPreferredAppMode", UxthemeCase::UnmeasuredAppMode))?;
    let previous = ctx.dll().preferred;
    ctx.dll_mut().preferred = mode;
    Ok(Reply::Return(previous.value()))
}

/// `ShouldAppsUseDarkMode()`。
///
/// # 契約
/// - 後: 暗くする指定のときだけ TRUE (システムの設定は明るい色) @test(sake::guests uxdark::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, ()) -> Result<Reply, End>)]
fn should_apps_use_dark_mode(ctx: &mut Ctx<'_, '_, Uxtheme>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(ctx.dll().preferred == PreferredAppMode::ForceDark)))
}

/// `GetIsImmersiveColorUsingHighContrast(キャッシュの使い方)`。
///
/// # 契約
/// - 拒む: 0 と 1 の外の値は `Unsupported`
/// - 後: ハイコントラストでないので FALSE @test(sake::guests uxdark::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (ValueType,)) -> Result<Reply, End>)]
fn get_is_immersive_color_using_high_contrast(ctx: &mut Ctx<'_, '_, Uxtheme>, (cache,): (ValueType,)) -> Result<Reply, End> {
    if cache.0 > 1 {
        return Err(unsupported("GetIsImmersiveColorUsingHighContrast", UxthemeCase::UnmeasuredAppMode));
    }
    initialize_themes(ctx.dll_mut());
    Ok(Reply::Return(FALSE_ANSWER))
}

/// FALSE。
const FALSE_ANSWER: u32 = 0;

/// `RefreshImmersiveColorPolicyState()`。システムの色の設定はプロセスの中で変わらないので、観測できる答えは変わらない。
///
/// # 契約
/// - 後: 何も返さず、指定と最後のエラーは変えない @test(sake::guests uxdark::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, ()) -> Result<Reply, End>)]
fn refresh_immersive_color_policy_state(ctx: &mut Ctx<'_, '_, Uxtheme>, (): ()) -> Result<Reply, End> {
    initialize_themes(ctx.dll_mut());
    Ok(Reply::Return(0))
}

/// `FlushMenuThemes()`。メニューのテーマは指定から毎回決まり、キャッシュが無い。
///
/// # 契約
/// - 後: 何も返さず、指定と最後のエラーは変えない @test(sake::guests uxdark::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, ()) -> Result<Reply, End>)]
const fn flush_menu_themes(_ctx: &mut Ctx<'_, '_, Uxtheme>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(0))
}
