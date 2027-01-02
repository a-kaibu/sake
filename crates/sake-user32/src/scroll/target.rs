//! SetScrollRange・SetScrollPos・ShowScrollBar の相手のウィンドウ。

use sake_user32_core::scroll::aimed::{self, other_window};
pub(super) use sake_user32_core::scroll::aimed::Seen;
use super::*;

/// 枠を変えた後の、位置も大きさも変わらない WM_WINDOWPOSCHANGED の旗。題名の欄のある子はこの旗から枠を測り直す
/// (guest/childscroll.golden)。
pub(super) const FRAMED_UNMOVED: u32 = 0x183F;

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
    // 見える棒のある子の枠は、見える子の作成で断る形なので、隠れた形を確かめる ([`crate::child::nonclient::barred`])。
    let open = seen == Seen::Child && crate::child::nonclient::open_frame(ctx.dll(), hwnd);
    if !open {
        crate::menu::set::own_frame(ctx, api, at, hwnd.0)?;
    }
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    if other_window(&ctx.dll().windows, window, seen, open) {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    if crate::menu::init::has_row(ctx.dll(), hwnd) {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    Ok(Some((ctx.dll().scrolls.of(hwnd), window.style)))
}

/// 子のウィンドウ `hwnd` の SetScrollRange・SetScrollPos の置いた結果: 題名の欄を描き直さない。題名の欄のある子は最後のエラーを 0
/// にし、見える棒のある子は最後のエラーを変えない。子でなければ変えない。
///
/// # 契約
/// - 後: 子は描き直し無し、題名の欄のある子は最後のエラーも 0 @test(sake::guests childframe::the_default_host_matches_windows) @test(sake::guests childscroll::the_default_host_matches_windows)
pub(super) fn for_child(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, (settled, how): (Settled, How)) -> Settled {
    let barred = crate::child::nonclient::barred(ctx.dll(), hwnd);
    aimed::for_handle(&ctx.dll().windows, hwnd, settled, barred, how)
}

/// 子の置いた結果 `settled` を [`put`] で覚える。見える棒のある子は様式を変えず、`redraw` なら棒を描き直す (guest/paneshown.golden)。
///
/// # 契約
/// - 拒む: 見える棒のある子の様式を変えるものと、[`put`] と棒の描画の拒むものなら `End`
/// - 後: 置いて `done` で終える @test(sake::guests paneshown::the_default_host_matches_windows) @test(sake::guests childscroll::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, (Settled, u32, How), bool, Done) -> Result<Reply, End>)]
pub(super) fn put_child(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, (settled, style, how): (Settled, u32, How), redraw: bool, done: Done) -> Result<Reply, End> {
    let barred = crate::child::nonclient::barred(ctx.dll(), hwnd);
    let settled = for_child(ctx, hwnd, (settled, how));
    let reply = put(ctx, api, hwnd, &settled, false, done)?;
    if barred && redraw && settled.style == style {
        crate::child::nonclient::paint(ctx, api, hwnd, 0)?;
    }
    Ok(reply)
}

/// ウィンドウ `hwnd` の様式の変わった枠を変える列の始めの段。見える開いた子は描き直す形で、WM_WINDOWPOSCHANGED の前に親と子を描き直すものに
/// する (guest/paneadd.golden)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 上の列 @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests paneadd::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Vec<Step>, End>)]
pub(super) fn reframed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let open = crate::child::nonclient::open_frame(ctx.dll(), hwnd);
    let reframe = if open { crate::menu::set::MENU_REFRAME.shown() } else { crate::menu::set::MENU_REFRAME };
    let mut steps = crate::menu::set::frame_steps(ctx, hwnd, reframe)?;
    let changed = steps.pop();
    steps.extend(crate::child::nonclient::exposed_steps(ctx.dll(), hwnd));
    steps.extend(changed);
    Ok(steps)
}
