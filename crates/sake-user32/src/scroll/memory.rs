//! ウィンドウのスクロールバーの覚え (範囲と位置) を読み書きする。

use sake::win::ctx::Ctx;
use sake::end::End;
use sake_num::{Absent, OrAbsent};
use sake::win::api::unsupported;
use sake_user32_core::scroll::{Arrows, Memory, Scroll, Side, Trail, Wanted};

use super::{Range, Ranges};
use crate::User;
use crate::cases::User32Case;
use crate::derived::bar::Extent;
use crate::frame::{WS_HSCROLL, WS_VSCROLL};
use crate::{Hwnd, Window};

/// 様式を `before` から `after` にする呼び出しが、見えるウィンドウで測った形 (バーの無いまま) か。
///
/// # 契約
/// - 後: 前にも後にも WS_HSCROLL も WS_VSCROLL も無ければ真 @kani(user_scroll_shown) @test(sake::guests wizbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32, u32) -> bool)]
pub(super) const fn shown_unchanged(before: u32, after: u32) -> bool {
    const BARS: u32 = WS_HSCROLL | WS_VSCROLL;
    before & BARS == 0 && after & BARS == 0
}

/// ウィンドウのスクロールバーの覚え。
///
/// # 契約
/// - 後: 範囲を置いていなければ既定の覚え @test(sake::guests scrollbars::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Window) -> Scroll)]
pub(super) fn remembered(window: &Window) -> Scroll {
    window.scroll.as_deref().copied().absent_default(Absent::Unset)
}

/// 手続きが自分で置いた、欄 `hwnd` の縦と、あれば横の範囲 (0 から最大まで、位置は 0) を覚える。
///
/// # 契約
/// - 拒む: 31 ビットに収まらない範囲は `Unsupported`、無いウィンドウは内部の不変条件の違反
/// - 後: 縦の範囲が `vertical`、横の範囲が `horizontal` (無ければ既定) で、次の SetScrollInfo は測っていないので断る跡 ([`Trail::Disabled`]) @test(sake::wizard wizlines_matches_japanese_windows) @test(sake::wizard wizmemo_matches_japanese_windows)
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
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(sake::win::state("範囲を置く欄が無い"))?;
    window.scroll = Some(Box::new(Scroll { memory: Memory::Held(ranges), trail: Trail::Disabled, wanted: Wanted::default(), arrows: Arrows::default(), toggled: false }));
    Ok(())
}

/// [`hold`] で置いた、`window` の縦の範囲。
///
/// # 契約
/// - 拒む: 範囲が無いか、最小か位置が 0 でなければ `None`
/// - 後: その範囲 @test(sake::wizard wizrich_matches_japanese_windows)
#[must_use]
pub(crate) fn held(window: &Window) -> Option<Extent> {
    let Memory::Held(ranges) = remembered(window).memory else { return None };
    match ranges.vertical {
        Range { min: 0, max, page, pos: 0 } => u32::try_from(max).ok().map(|max| Extent { max, page }),
        Range { .. } => None,
    }
}

/// `window` の横の棒の範囲。
///
/// # 契約
/// - 拒む: 範囲が無いか、最小か位置が 0 でなければ `None`
/// - 後: その範囲 @test(sake::guests childframe::the_default_host_matches_windows)
#[must_use]
pub(crate) fn held_across(window: &Window) -> Option<Extent> {
    let Memory::Held(ranges) = remembered(window).memory else { return None };
    match ranges.horizontal {
        Range { min: 0, max, page, pos: 0 } => u32::try_from(max).ok().map(|max| Extent { max, page }),
        Range { .. } => None,
    }
}

/// ウィンドウ `hwnd` のスクロールバーの覚えと様式を替える。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 覚えが `scroll`、様式が `style` @test(sake::guests scrollbars::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Scroll, u32) -> Result<(), End>)]
pub(super) fn remember(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, scroll: Scroll, style: u32) -> Result<(), End> {
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    window.scroll = Some(Box::new(scroll));
    window.style = style;
    Ok(())
}
