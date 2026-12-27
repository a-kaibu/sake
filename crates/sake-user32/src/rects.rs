//! user32 の RECT の関数 (guest/gdirect.golden で測った規則)。
//!
//! 矩形はゲストのメモリの 4 つの i32 (左・上・右・下)。幅か高さが 0 か負なら空。

use sake::win::args::Coord;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::guest::Va;
use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, read_rect_16, unsupported};
use sake::win::Reply;
use sake_geom::Point;
use sake_user32_core::rects::{difference, empty, inflate, intersection, offset, union};
use super::Rect;

/// RECT の関数。
pub static APIS: [Api; 10] = [
    row!(User32, "SetRect", set_rect, crate::frame::FirstUse::CALLED),
    row!(User32, "SetRectEmpty", portable set_rect_empty),
    row!(User32, "CopyRect", copy_rect),
    row!(User32, "InflateRect", portable inflate_rect),
    row!(User32, "OffsetRect", portable offset_rect),
    row!(User32, "IsRectEmpty", is_rect_empty),
    row!(User32, "UnionRect", union_rect),
    row!(User32, "IntersectRect", portable intersect_rect),
    row!(User32, "SubtractRect", subtract_rect),
    row!(User32, "EqualRect", portable equal_rect),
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


/// 読んだ 4 つの欄の矩形。
const fn framed([left, top, right, bottom]: [i32; 4]) -> Rect {
    Rect { left, top, right, bottom }
}

/// 書き戻す 4 つの欄。
const fn edges(Rect { left, top, right, bottom }: Rect) -> [i32; 4] {
    [left, top, right, bottom]
}

/// 矩形を立てて TRUE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
fn set_rect(ctx: &mut Ctx<'_, '_, User>, (rect, l, t, r, b): (Va, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    if rect.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    write_rect_at(ctx, "SetRect", rect.get(), [l.0, t.0, r.0, b.0])?;
    Ok(Reply::Return(TRUE))
}

/// 矩形を 0 にして TRUE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn set_rect_empty(ctx: &mut Ctx<'_, '_, User>, (rect,): (Va,)) -> Result<Reply, End> {
    if rect.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    write_rect_at(ctx, "SetRectEmpty", rect.get(), [0, 0, 0, 0])?;
    Ok(Reply::Return(TRUE))
}

/// 矩形を複写して TRUE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va)) -> Result<Reply, End>)]
fn copy_rect(ctx: &mut Ctx<'_, '_, User>, (dst, src): (Va, Va)) -> Result<Reply, End> {
    if dst.get() == 0 || src.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let rect = read_rect_at(ctx, "CopyRect", src.get())?;
    write_rect_at(ctx, "CopyRect", dst.get(), rect)?;
    Ok(Reply::Return(TRUE))
}

/// 4 辺を変換して書き戻し TRUE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Va, Coord, Coord), fn(Rect, Point<i32>) -> Rect) -> Result<Reply, End>)]
fn transform(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (rect, dx, dy): (Va, Coord, Coord), op: fn(Rect, Point<i32>) -> Rect) -> Result<Reply, End> {
    if rect.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let original = read_rect_at(ctx, api, rect.get())?;
    let out = op(framed(original), Point { x: dx.0, y: dy.0 });
    write_rect_at(ctx, api, rect.get(), edges(out))?;
    Ok(Reply::Return(TRUE))
}



/// 左右に dx・上下に dy だけ膨らませて TRUE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Coord, Coord)) -> Result<Reply, End>)]
fn inflate_rect(ctx: &mut Ctx<'_, '_, User>, args: (Va, Coord, Coord)) -> Result<Reply, End> {
    transform(ctx, "InflateRect", args, inflate)
}

/// dx・dy だけずらして TRUE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Coord, Coord)) -> Result<Reply, End>)]
fn offset_rect(ctx: &mut Ctx<'_, '_, User>, args: (Va, Coord, Coord)) -> Result<Reply, End> {
    transform(ctx, "OffsetRect", args, offset)
}

/// 幅か高さが 0 か負なら TRUE。NULL なら TRUE (実機で測った)。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_rect_empty(ctx: &mut Ctx<'_, '_, User>, (rect,): (Va,)) -> Result<Reply, End> {
    if rect.get() == 0 {
        return Ok(Reply::Return(TRUE));
    }
    Ok(Reply::Return(if empty(framed(read_rect_at(ctx, "IsRectEmpty", rect.get())?)) { TRUE } else { FALSE }))
}

/// 二つの矩形を両方とも読み終えてから結果を書き戻す。出力先と入力の番地が同じでもよい。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Va, Va, Va), fn(Rect, Rect) -> Rect) -> Result<Reply, End>)]
fn combine(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (dst, a, b): (Va, Va, Va), op: fn(Rect, Rect) -> Rect) -> Result<Reply, End> {
    if dst.get() == 0 || a.get() == 0 || b.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let first = read_rect_at(ctx, api, a.get())?;
    let second = read_rect_at(ctx, api, b.get())?;
    let out = op(framed(first), framed(second));
    write_rect_at(ctx, api, dst.get(), edges(out))?;
    Ok(Reply::Return(u32::from(!empty(out))))
}




/// 空でない入力を囲む矩形を書いて TRUE。両方空なら 0 を書いて FALSE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va, Va)) -> Result<Reply, End>)]
fn union_rect(ctx: &mut Ctx<'_, '_, User>, args: (Va, Va, Va)) -> Result<Reply, End> {
    combine(ctx, "UnionRect", args, union)
}

/// 重なりを書く。重なりが空 (接するだけも) なら 0 を書いて FALSE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va, Va)) -> Result<Reply, End>)]
fn intersect_rect(ctx: &mut Ctx<'_, '_, User>, args: (Va, Va, Va)) -> Result<Reply, End> {
    combine(ctx, "IntersectRect", args, intersection)
}

/// a から b を引いた残りを囲む矩形を書く。初めから a が空ならそのまま FALSE。全部引かれるなら 0 を書いて FALSE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va, Va)) -> Result<Reply, End>)]
fn subtract_rect(ctx: &mut Ctx<'_, '_, User>, args: (Va, Va, Va)) -> Result<Reply, End> {
    combine(ctx, "SubtractRect", args, difference)
}

/// 4 つの欄が全て同じなら TRUE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va)) -> Result<Reply, End>)]
fn equal_rect(ctx: &mut Ctx<'_, '_, User>, (a, b): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "EqualRect";
    if a.get() == 0 || b.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let ra = read_rect_at(ctx, API, a.get())?;
    let rb = read_rect_at(ctx, API, b.get())?;
    Ok(Reply::Return(if ra == rb { TRUE } else { FALSE }))
}
