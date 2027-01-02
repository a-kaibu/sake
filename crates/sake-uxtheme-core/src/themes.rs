//! テーマの有無を問う関数 (`IsAppThemed`・`IsThemeActive`・`GetThemeAppProperties`) と、名前の無いダークモードの関数
//! (序数 104・106・132・135・136)。
//!
//! テーマの有無の問いは Windows 実機 (808、guest/uxtheme.golden と、Common-Controls 6 の manifest のある
//! guest/uxthemev6.golden。二つの答えは同じ) で測った:
//! - IsAppThemed はプロセスで最初の呼び出しが FALSE、二度目からは TRUE。
//! - IsThemeActive は TRUE、GetThemeAppProperties は STAP_ALLOW_NONCLIENT | STAP_ALLOW_CONTROLS (3)。
//! - どれも最後のエラーを 0 にする。
//!
//! ダークモードの関数の答えは CI の guest/uxdark.golden。どれも最後のエラーを変えない。

use sake_save::Save;
use sake_winapi::args::ValueType;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::cases::UxthemeCase;

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

/// STAP_ALLOW_NONCLIENT | STAP_ALLOW_CONTROLS。
const APP_PROPERTIES: u32 = 0x0000_0003;

/// プロセスの暗い色の指定 (PreferredAppMode)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum PreferredAppMode {
    /// 指定しない (システムの設定は明るい色)。
    #[default]
    Default,
    /// システムの設定が暗ければ暗くする。
    AllowDark,
    /// 暗くする。
    ForceDark,
    /// 明るくする。
    ForceLight,
}

impl PreferredAppMode {
    /// 引数の値の指定。
    const fn from_value(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::Default),
            1 => Some(Self::AllowDark),
            2 => Some(Self::ForceDark),
            3 => Some(Self::ForceLight),
            _ => None,
        }
    }

    /// 返り値の値。
    const fn value(self) -> u32 {
        match self {
            Self::Default => 0,
            Self::AllowDark => 1,
            Self::ForceDark => 2,
            Self::ForceLight => 3,
        }
    }
}

/// テーマの有無の問いと暗い色の状態 (プロセスごと)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Themes {
    /// プロセスで IsAppThemed か、テーマを初期化する関数 (序数 104・106) を呼んだか (どれも呼んでいないときの IsAppThemed だけが
    /// FALSE を返す)。
    app_asked: bool,
    /// プロセスで IsAppThemed より前に uxtheme の他の関数を呼んだか (その後の最初の IsAppThemed は測っていない)。
    other_asked: bool,
    /// 暗い色の指定 (SetPreferredAppMode)。
    preferred: PreferredAppMode,
}

impl Themes {
    /// uxtheme の IsAppThemed でない関数を呼んだことにする。
    ///
    /// # 契約
    /// - 後: その後の最初の IsAppThemed は、前に呼んでいなければ扱わない使い方 @test(sake-uxtheme-core::themes tests::the_first_question_after_another_function_is_refused)
    pub const fn called(&mut self) {
        self.other_asked = true;
    }

    /// テーマを初期化する関数 (序数 104・106) を呼んだ。ほかの uxtheme の関数を先に呼んでいれば、測っていないので変えない。
    const fn initialize(&mut self) {
        if !self.other_asked {
            self.app_asked = true;
        }
    }
}

/// 最後のエラーを 0 にする答え。
const fn cleared(value: u32) -> Answer {
    Answer::fail(WinError::SUCCESS, value)
}

/// `IsAppThemed()`。
///
/// # 契約
/// - 拒む: プロセスで最初の呼び出しが uxtheme の他の関数の後 (測っていない) は `Refused`
/// - 後: 前に呼んでいなければ FALSE、呼んでいれば TRUE を返し、プロセスで呼んだことにし、最後のエラーを 0 にする @test(sake-uxtheme-core::themes tests::only_the_first_question_answers_false) @test(sake::guests uxtheme::the_default_host_matches_windows) @test(sake::guests uxthemev6::the_default_host_matches_windows)
pub fn is_app_themed(themes: &mut Themes, (): ()) -> Result<Answer, Halt> {
    let asked = themes.app_asked;
    if !asked && themes.other_asked {
        return Err(Halt::Refused(UxthemeCase::FirstAppThemedAfterOthers.into()));
    }
    themes.app_asked = true;
    Ok(cleared(u32::from(asked)))
}

/// `IsThemeActive()`。
///
/// # 契約
/// - 後: TRUE を返し、最後のエラーを 0 にする @test(sake-uxtheme-core::themes tests::the_first_question_after_another_function_is_refused) @test(sake::guests uxtheme::the_default_host_matches_windows)
pub const fn is_theme_active(themes: &mut Themes, (): ()) -> Result<Answer, Halt> {
    themes.called();
    Ok(cleared(1))
}

/// `GetThemeAppProperties()`。
///
/// # 契約
/// - 後: STAP_ALLOW_NONCLIENT | STAP_ALLOW_CONTROLS (3) を返し、最後のエラーを 0 にする @test(sake-uxtheme-core::themes tests::the_first_question_after_another_function_is_refused) @test(sake::guests uxtheme::the_default_host_matches_windows)
pub const fn get_theme_app_properties(themes: &mut Themes, (): ()) -> Result<Answer, Halt> {
    themes.called();
    Ok(cleared(APP_PROPERTIES))
}

/// `SetPreferredAppMode(指定)`。
///
/// # 契約
/// - 拒む: 0..=3 の外の指定は `Refused`
/// - 後: 前の指定を返して新しい指定にする。最後のエラーは変えない @test(sake-uxtheme-core::themes tests::setting_a_mode_returns_the_previous_one) @test(sake::guests uxdark::the_default_host_matches_windows)
pub fn set_preferred_app_mode(themes: &mut Themes, (value,): (ValueType,)) -> Result<Answer, Halt> {
    let mode = PreferredAppMode::from_value(value.0).ok_or_else(|| Halt::Refused(UxthemeCase::UnmeasuredAppMode.into()))?;
    let previous = core::mem::replace(&mut themes.preferred, mode);
    Ok(Answer::new(previous.value()))
}

/// `ShouldAppsUseDarkMode()`。
///
/// # 契約
/// - 後: 暗くする指定のときだけ TRUE (システムの設定は明るい色) @test(sake-uxtheme-core::themes tests::setting_a_mode_returns_the_previous_one) @test(sake::guests uxdark::the_default_host_matches_windows)
#[expect(clippy::trivially_copy_pass_by_ref, reason = "処理は、表から状態を参照で受け取る")]
pub fn should_apps_use_dark_mode(themes: &Themes, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(themes.preferred == PreferredAppMode::ForceDark)))
}

/// `GetIsImmersiveColorUsingHighContrast(キャッシュの使い方)`。
///
/// # 契約
/// - 拒む: 0 と 1 の外の値は `Refused`
/// - 後: ハイコントラストでないので FALSE。テーマを初期化する @test(sake-uxtheme-core::themes tests::initializing_makes_the_first_question_true) @test(sake::guests uxdark::the_default_host_matches_windows)
pub fn get_is_immersive_color_using_high_contrast(themes: &mut Themes, (cache,): (ValueType,)) -> Result<Answer, Halt> {
    if cache.0 > 1 {
        return Err(Halt::Refused(UxthemeCase::UnmeasuredAppMode.into()));
    }
    themes.initialize();
    Ok(Answer::new(0))
}

/// `RefreshImmersiveColorPolicyState()`。システムの色の設定はプロセスの中で変わらないので、観測できる答えは変わらない。
///
/// # 契約
/// - 後: テーマを初期化し、指定と最後のエラーは変えない @test(sake-uxtheme-core::themes tests::initializing_makes_the_first_question_true) @test(sake::guests uxdark::the_default_host_matches_windows)
pub const fn refresh_immersive_color_policy_state(themes: &mut Themes, (): ()) -> Result<Answer, Halt> {
    themes.initialize();
    Ok(Answer::new(0))
}

/// `FlushMenuThemes()`。メニューのテーマは指定から毎回決まり、キャッシュが無い。
///
/// # 契約
/// - 後: 何も返さず、状態を変えない @test(sake-uxtheme-core::themes tests::initializing_makes_the_first_question_true) @test(sake::guests uxdark::the_default_host_matches_windows)
pub const fn flush_menu_themes((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(0))
}
