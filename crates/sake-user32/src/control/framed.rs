//! 矩形と枠の固定文の描き方。

use super::super::syscolor::Color;
use super::look::Look;
use sake_user32_core::frames::{Painted, Shade, painted};

/// 濃さ `shade` の色。
///
/// # 契約
/// - 後: 黒は三次元の濃い影、灰は影、白はウィンドウの色 (Windows 実機 guest/ctlframe.golden) @test(sake::guests ctlframe::the_default_host_matches_windows)
const fn shaded(shade: Shade) -> Color {
    match shade {
        Shade::Black => Color::DarkShadow3d,
        Shade::Gray => Color::Shadow3d,
        Shade::White => Color::Window,
    }
}

/// 矩形か枠の固定文の様式 `style` の描き方。SS_ETCHEDFRAME は `None`。
///
/// # 契約
/// - 後: 黒は三次元の濃い影、灰は影、白はウィンドウの色 (Windows 実機 guest/ctlframe.golden) @test(sake::guests ctlframe::the_default_host_matches_windows)
pub(super) const fn framed(style: u32) -> Option<Look> {
    match painted(style) {
        Some(Painted::Rect(shade)) => Some(Look::Filled(shaded(shade))),
        Some(Painted::Frame(shade)) => Some(Look::Outlined(shaded(shade))),
        None => None,
    }
}
