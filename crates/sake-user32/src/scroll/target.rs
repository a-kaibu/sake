//! SetScrollRange・SetScrollPos・ShowScrollBar の相手のウィンドウ。

use super::*;

/// 枠を変えた後の、位置も大きさも変わらない WM_WINDOWPOSCHANGED の旗。題名の欄のある子はこの旗から枠を測り直す
/// (guest/childscroll.golden)。
pub(super) const FRAMED_UNMOVED: u32 = 0x183F;

/// 見える印のあるウィンドウを受けるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seen {
    /// 受けない。
    Refused,
    /// 隠れた親の中の、題名の欄と大きさの枠のある子は受ける (guest/childscroll.golden)。
    HiddenParentChild,
}

/// 範囲やバーを置くウィンドウの覚えと様式。無いウィンドウは `None`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、題名の欄の無いウィンドウ、`seen` の受けない見えるウィンドウ、メニューの行のあるウィンドウ、枠を測っていないウィンドウなら `End`
/// - 後: ウィンドウが無ければ `None`、他は覚えと様式 @test(sake::guests scrollbar::the_default_host_matches_windows) @test(sake::guests childscroll::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &str, Hwnd, Seen) -> Result<Option<(Scroll, u32)>, End>)]
pub(super) fn placing(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, seen: Seen) -> Result<Option<(Scroll, u32)>, End> {
    let at = ctx.at();
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(None);
    }
    crate::paint::own(ctx, api, hwnd.0)?;
    let window = crate::menu::set::own_frame(ctx, api, at, hwnd.0)?;
    let child = window.style & WS_CHILD != 0;
    let shown = window.visible()
        && !(seen == Seen::HiddenParentChild
            && crate::child::nonclient::captioned_child(window.style, window.ex_style)
            && matches!(window.family, crate::Family::Child { parent, .. } if !ctx.dll().windows.shown(parent)));
    if !crate::frame::captioned(window.style) && !child || shown || crate::frame::modal_window(Styles { style: sake_user32_core::styles::without_bars(window.style), ex_style: window.ex_style }) {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    if crate::menu::init::has_row(ctx.dll(), hwnd) {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    Ok(Some((ctx.dll().scrolls.of(hwnd), window.style)))
}

/// 子のウィンドウ `hwnd` の SetScrollRange・SetScrollPos の置いた結果: 題名の欄を描き直さない。題名の欄のある子は最後のエラーを 0
/// にする。子でなければ変えない。
///
/// # 契約
/// - 後: 子は描き直し無し、題名の欄のある子は最後のエラーも 0 @test(sake::guests childframe::the_default_host_matches_windows) @test(sake::guests childscroll::the_default_host_matches_windows)
pub(super) fn for_child(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, settled: Settled) -> Settled {
    let Some(window) = ctx.dll().window(hwnd.0).filter(|window| window.style & WS_CHILD != 0) else { return settled };
    let error = if crate::child::nonclient::captioned_child(window.style, window.ex_style) { Some(LastError::Success) } else { settled.error };
    Settled { draws: 0, error, ..settled }
}
