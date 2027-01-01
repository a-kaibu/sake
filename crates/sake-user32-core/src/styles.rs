//! ウィンドウの様式 (WS_*) のビットの組み替え。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// WS_SYSMENU。
pub const WS_SYSMENU: u32 = 0x0008_0000;

/// WS_POPUP。
pub const WS_POPUP: u32 = 0x8000_0000;
/// WS_MINIMIZEBOX。
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
/// WS_MAXIMIZEBOX。
pub const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
/// 題名の欄・システムメニュー・最小化のボタン (ポップアップの WS_CLIPSIBLINGS を除いた様式)。
pub const CAPTIONED_POPUP_BODY: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップの、WS_POPUP と WS_CLIPCHILDREN の他の様式。
pub const CAPTIONED_POPUP: u32 = CAPTIONED_POPUP_BODY | WS_CLIPSIBLINGS;
/// WS_VISIBLE。
pub const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_CLIPSIBLINGS。
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
/// クラスの様式 CS_OWNDC。
pub const CS_OWNDC: u32 = 0x0020;
/// クラスの様式 CS_CLASSDC。
pub const CS_CLASSDC: u32 = 0x0040;
/// クラスの様式 CS_PARENTDC。
pub const CS_PARENTDC: u32 = 0x0080;
/// WS_CLIPCHILDREN。
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
/// WS_DISABLED。
pub const WS_DISABLED: u32 = 0x0800_0000;
/// WS_MAXIMIZE。
pub const WS_MAXIMIZE: u32 = 0x0100_0000;
/// WS_MINIMIZE。
pub const WS_MINIMIZE: u32 = 0x2000_0000;
/// WS_BORDER。
pub const WS_BORDER: u32 = 0x0080_0000;
/// WS_DLGFRAME。
pub const WS_DLGFRAME: u32 = 0x0040_0000;
/// WS_CAPTION。
pub const WS_CAPTION: u32 = WS_BORDER | WS_DLGFRAME;
/// WS_VSCROLL。
pub const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_HSCROLL。
pub const WS_HSCROLL: u32 = 0x0010_0000;
/// WS_THICKFRAME。
pub const WS_THICKFRAME: u32 = 0x0004_0000;

/// WS_DISABLED を `disabled` に合わせた様式 (EnableWindow)。
///
/// # 契約
/// - 後: `disabled` なら WS_DISABLED を足し、他は外す。他のビットは変えない @test(disabling_changes_one_bit) @kani(user_window_disabled_style)
#[must_use]
pub const fn disabled(style: u32, disabled: bool) -> u32 {
    if disabled { style | WS_DISABLED } else { style & !WS_DISABLED }
}

/// IsWindowEnabled の答え。
///
/// # 契約
/// - 後: WS_DISABLED が無ければ真 (Windows 実機 guest/dialog.golden の enable.off・enable.on) @test(disabling_changes_one_bit) @kani(user_window_disabled_style)
#[must_use]
pub const fn enabled(style: u32) -> bool {
    style & WS_DISABLED == 0
}

/// スクロールバーの様式を除いた様式。
///
/// # 契約
/// - 後: WS_VSCROLL と WS_HSCROLL だけを外す @test(removed_bits_are_the_only_change)
#[must_use]
pub const fn without_bars(style: u32) -> u32 {
    style & !(WS_VSCROLL | WS_HSCROLL)
}

/// 最小化したウィンドウの、元に戻したときの枠を決める様式。
///
/// # 契約
/// - 後: WS_VSCROLL・WS_HSCROLL・WS_MINIMIZE だけを外す @test(removed_bits_are_the_only_change)
#[must_use]
pub const fn restored(style: u32) -> u32 {
    without_bars(style) & !WS_MINIMIZE
}

/// ウィンドウの枠の幅を決める様式。最大化した、大きさを変える枠と題名の欄のあるウィンドウの枠は、最大化の前と同じ幅で、画面の
/// 外へはみ出る。無効にしても枠の幅は変わらない (Windows 実機 guest/maxbar.golden)。
///
/// # 契約
/// - 後: WS_VSCROLL・WS_HSCROLL・WS_DISABLED を外し、WS_CAPTION と WS_THICKFRAME があれば WS_MAXIMIZE も外す @test(removed_bits_are_the_only_change) @test(sake::guests maxbar::the_default_host_matches_windows)
#[must_use]
pub const fn framing(style: u32) -> u32 {
    let sizing = WS_CAPTION | WS_THICKFRAME;
    let bare = disabled(without_bars(style), false);
    if bare & sizing == sizing { bare & !WS_MAXIMIZE } else { bare }
}

/// WS_VISIBLE を除いた様式 (作り終えてから見せるウィンドウ)。
///
/// # 契約
/// - 後: WS_VISIBLE だけを外す @test(removed_bits_are_the_only_change)
#[must_use]
pub const fn hidden(style: u32) -> u32 {
    style & !WS_VISIBLE
}

/// WS_VSCROLL を除いた様式 (ComboBox を引き継いだクラスの WM_NCCREATE が外す)。
///
/// # 契約
/// - 後: WS_VSCROLL だけを外す @test(removed_bits_are_the_only_change)
#[must_use]
pub const fn without_vscroll(style: u32) -> u32 {
    style & !WS_VSCROLL
}

/// 様式 `style` のうち WS_VISIBLE のビット。
///
/// # 契約
/// - 後: WS_VISIBLE だけを残す @test(removed_bits_are_the_only_change)
#[must_use]
pub const fn visibility(style: u32) -> u32 {
    style & WS_VISIBLE
}

/// 拡張の様式 `ex_style` のダイアログの子の進み具合の棒の、作った後の拡張の様式。`themed` は Common-Controls 6 の棒。
///
/// # 契約
/// - 後: WS_EX_CLIENTEDGE と WS_EX_WINDOWEDGE を外す。版 6 の棒は絵の枠を自分で描くので縁の様式を持たない (Windows 実機
///   guest/progcc6.golden の ex)。他は WS_EX_STATICEDGE を足す (guest/dialog.golden) @test(a_bar_keeps_only_its_own_edge) @test(sake::guests progcc6::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub const fn bar_edge(ex_style: u32, themed: bool) -> u32 {
    let bare = ex_style & !0x0000_0300;
    if themed { bare } else { bare | 0x0002_0000 }
}

/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップ (実機で測った Delphi の TApplication の様式) か。
///
/// # 契約
/// - 後: WS_POPUP があり、WS_POPUP と WS_CLIPCHILDREN の他が [`CAPTIONED_POPUP`] なら真 @kani(user_captioned_popup) @test(sake::translated guest::delphiapp::the_translated_run_matches_windows)
#[must_use]
pub const fn is_captioned_popup(style: u32) -> bool {
    style & WS_POPUP != 0 && style & !(WS_POPUP | WS_CLIPCHILDREN) == CAPTIONED_POPUP
}
