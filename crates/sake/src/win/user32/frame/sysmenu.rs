//! 様式から決まるシステムメニュー。

use super::{WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE};

/// 様式から決まる、ウィンドウのシステムメニュー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemMenu {
    /// 7 つの項目のメニュー (ボタンと枠の様式によらず同じ項目)。
    Standard,
    /// メニューが無い (GetSystemMenu は NULL)。
    Absent,
    /// Windows で測っていない様式。
    Unmeasured,
}

/// 様式 `style` のウィンドウのシステムメニュー。
///
/// Windows 実機 (guest/sysmenusingle.golden・sysmenuthick.golden・formsys.golden・qlieform.golden・delphiapp.golden、見えるもの sysmenuvis.golden): 題名の欄と WS_SYSMENU のある親の無いウィンドウは、
/// ポップアップでも重なるウィンドウでも、枠と最小化・最大化のボタンがあってもなくても、同じ状態の同じ 7 つの項目を持つ。WS_SYSMENU が無ければ
/// メニューが無い。
///
/// # 契約
/// - 後: WS_VISIBLE・WS_POPUP・WS_CLIPCHILDREN・WS_THICKFRAME・WS_MINIMIZEBOX・WS_MAXIMIZEBOX の他が WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS なら `Standard`、WS_CAPTION | WS_CLIPSIBLINGS なら `Absent`、他は `Unmeasured` @test(sake::guests sysmenusingle::the_default_host_matches_windows) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @test(sake::guests formsys::the_default_host_matches_windows) @test(sake::guests sysmenuvis::the_default_host_matches_windows) @kani(user_measured_system_menu_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32) -> SystemMenu)]
#[must_use]
pub const fn system_menu(style: u32) -> SystemMenu {
    const TITLED: u32 = WS_CAPTION | WS_CLIPSIBLINGS;
    const WITH_MENU: u32 = TITLED | WS_SYSMENU;
    match style & !(WS_VISIBLE | WS_POPUP | WS_CLIPCHILDREN | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX) {
        WITH_MENU => SystemMenu::Standard,
        TITLED => SystemMenu::Absent,
        _ => SystemMenu::Unmeasured,
    }
}
