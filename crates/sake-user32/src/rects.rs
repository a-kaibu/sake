//! user32 の RECT の関数の表の行 (規則は [`sake_user32_core::rects`]) と SetWindowPlacement の行、他の関数が矩形を読み書きする入口。

mod placement;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, read_rect_16, unsupported};
use sake::win::ctx::Ctx;
use sake_user32_core::rects::calls;

use super::Rect;
use crate::User;
use crate::ask::memory;
use crate::cases::User32Case;
use crate::frame::FirstUse;

/// RECT の関数。
pub static APIS: [Api; 11] = [
    row!(User32, "SetWindowPlacement", portable placement::set_window_placement),
    row!(User32, "SetRect", pure(memory) calls::set_rect, FirstUse::CALLED),
    row!(User32, "SetRectEmpty", pure(memory) calls::set_rect_empty),
    row!(User32, "CopyRect", pure(memory) calls::copy_rect),
    row!(User32, "InflateRect", pure(memory) calls::inflate_rect),
    row!(User32, "OffsetRect", pure(memory) calls::offset_rect),
    row!(User32, "IsRectEmpty", pure(memory) calls::is_rect_empty),
    row!(User32, "UnionRect", pure(memory) calls::union_rect),
    row!(User32, "IntersectRect", pure(memory) calls::intersect_rect),
    row!(User32, "SubtractRect", pure(memory) calls::subtract_rect),
    row!(User32, "EqualRect", pure(memory) calls::equal_rect),
];

/// 矩形を読む。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<[i32; 4], End>)]
pub(super) fn read_rect_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<[i32; 4], End> {
    let at = ctx.at();
    match read_rect_16(ctx.core().process, ctx.env(), at, addr)? {
        Ok(words) => Ok(words),
        Err(_) => Err(unsupported(api, User32Case::UnreadableRect)),
    }
}

/// 矩形を書く。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, [i32; 4]) -> Result<(), End>)]
pub(super) fn write_rect_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32, [left, top, right, bottom]: [i32; 4]) -> Result<(), End> {
    let bytes = Rect { left, top, right, bottom }.bytes();
    if ctx.write_or_raise(Va::new(addr), &bytes)?.is_err() {
        return Err(unsupported(api, User32Case::UnwritableRect));
    }
    Ok(())
}
