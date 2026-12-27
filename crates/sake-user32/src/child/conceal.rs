//! 見える子を隠して、親の下を描き直す段の列。

use super::{CONCEAL_FLAGS, PLACED_FLAGS, Spot, erase, placing};
use super::super::Hwnd;
use super::super::seq::{Effect, Send, Step, Words};
use crate::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::WM_SHOWWINDOW;

/// 見える親 `parent` の中で、`spot` にある見える子 `hwnd` を隠す段。
///
/// # 契約
/// - 後: 子へ WM_SHOWWINDOW (0)・WM_WINDOWPOSCHANGING、隠す、親へ WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED、面をホストへ見せる段。親の更新の領域は残る @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
pub(crate) fn conceal_steps(hwnd: Hwnd, parent: Hwnd, spot: Spot) -> Vec<Step> {
    let Spot { rect, place } = spot;
    vec![
        Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 0, lparam: 0 })),
        placing(hwnd, WM_WINDOWPOSCHANGING, [0; 4], CONCEAL_FLAGS),
        Step::Effect(Effect::HideChild(hwnd)),
        Step::Effect(Effect::Uncover { hwnd: parent, rect }),
        erase(parent),
        placing(hwnd, WM_WINDOWPOSCHANGED, place, CONCEAL_FLAGS | PLACED_FLAGS),
        Step::Effect(Effect::Present(parent)),
    ]
}
