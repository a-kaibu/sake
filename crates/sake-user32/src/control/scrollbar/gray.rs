//! フォーカスを持つ棒のキャレット: つまみの中の灰色の矩形 (Windows 実機 guest/scrollmsg.golden)。

use sake::end::End;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_geom::{Point, Rect};
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_user32_core::scrollctl::{caret, gray};

use super::bar;
use crate::User;

/// 棒 `hwnd` のキャレットの矩形。つまみが無ければ空。
pub(in crate::control) fn caret_area(user: &User, hwnd: Hwnd) -> Area {
    let rect = bar(user, hwnd).and_then(|(shape, held)| caret(shape, held.range)).absent(Absent::NotFound, Rect::default());
    area(rect)
}

/// 棒 `hwnd` のキャレットを捨てる。GetCaretPos は捨てた後もその位置を答える (guest/scrollmsg.golden の no_tab)。
pub(super) fn drop_caret(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let thread = ctx.thread();
    if !super::super::caret::holds(ctx.dll(), thread, hwnd) {
        return Ok(());
    }
    let at = caret_area(ctx.dll(), hwnd);
    super::super::caret::discard(ctx, hwnd)?;
    let carets = &mut ctx.dll_mut().carets;
    carets.show(thread, sake::win::args::Hwnd(hwnd.0), Point { x: i32::clamped(at.left), y: i32::clamped(at.top) });
    carets.destroy(thread);
    Ok(())
}

/// 灰色のキャレット `at` を反転する命令。
pub(in crate::control) fn gray_ops(at: Area) -> Vec<Op> {
    let rect = Rect { left: i32::clamped(at.left), top: i32::clamped(at.top), right: i32::clamped(at.right), bottom: i32::clamped(at.bottom) };
    gray(rect).into_iter().map(|pixel| Op::Invert(area(pixel))).collect()
}

/// クライアントの矩形を描く面の矩形にする。
fn area(Rect { left, top, right, bottom }: Rect<i32>) -> Area {
    Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) }
}
