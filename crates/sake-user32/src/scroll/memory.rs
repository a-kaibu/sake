//! ウィンドウのスクロールバーの覚え (範囲と位置) を読み書きする。

use sake::win::ctx::Ctx;
use sake::end::End;
use sake::win::api::unsupported;
use sake_user32_core::scroll::{Scroll, Side};

use super::{Range, Ranges};
use crate::User;
use crate::cases::User32Case;
use crate::derived::bar::Extent;
use crate::frame::{WS_HSCROLL, WS_VSCROLL};
use crate::Hwnd;

/// 様式を `before` から `after` にする呼び出しが、見えるウィンドウで測った形 (バーの無いまま) か。
///
/// # 契約
/// - 後: 前にも後にも WS_HSCROLL も WS_VSCROLL も無ければ真 @kani(user_scroll_shown) @test(sake::guests wizbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32, u32) -> bool)]
pub(super) const fn shown_unchanged(before: u32, after: u32) -> bool {
    const BARS: u32 = WS_HSCROLL | WS_VSCROLL;
    before & BARS == 0 && after & BARS == 0
}

/// 手続きが自分で置いた、欄 `hwnd` の縦と、あれば横の範囲 (0 から最大まで、位置は 0) を覚える。
///
/// # 契約
/// - 拒む: 31 ビットに収まらない範囲は `Unsupported`、無いウィンドウは内部の不変条件の違反
/// - 後: 縦の範囲が `vertical`、横の範囲が `horizontal` (無ければ既定) で、次の SetScrollInfo は測っていないので断る跡 ([`Trail::Disabled`]) @test(sake::guests japan::wizlines::the_japanese_host_matches_windows) @test(sake::guests japan::wizmemo::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Extent, Option<Extent>) -> Result<(), End>)]
pub(crate) fn hold(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, vertical: Extent, horizontal: Option<Extent>) -> Result<(), End> {
    let range = |Extent { max, page }| match i32::try_from(max) {
        Ok(max) => Ok(Range { min: 0, max, page, pos: 0 }),
        Err(_) => Err(unsupported("元の手続きのスクロールバー", User32Case::RichTextOverLimit)),
    };
    let mut ranges = Ranges::DEFAULT.with(Side::Vertical, range(vertical)?);
    if let Some(horizontal) = horizontal {
        ranges = ranges.with(Side::Horizontal, range(horizontal)?);
    }
    let user = ctx.dll_mut();
    if user.windows.get(&hwnd).is_none() {
        return Err(sake::win::state("範囲を置く欄が無い"));
    }
    user.scrolls.hold(hwnd, ranges);
    Ok(())
}

/// ウィンドウ `hwnd` のスクロールバーの覚えと様式を替える。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 覚えが `scroll`、様式が `style` @test(sake::guests scrollbars::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Scroll, u32) -> Result<(), End>)]
pub(super) fn remember(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, scroll: Scroll, style: u32) -> Result<(), End> {
    let user = ctx.dll_mut();
    user.windows.get_mut(hwnd).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?.style = style;
    user.scrolls.keep(hwnd, scroll);
    Ok(())
}
