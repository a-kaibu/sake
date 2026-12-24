//! user32 の RECT の関数 (guest/gdirect.golden で測った規則)。
//!
//! 矩形はゲストのメモリの 4 つの i32 (左・上・右・下)。幅か高さが 0 か負なら空。

use crate::win::args::Coord;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::guest::Va;
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, read_rect_16, unsupported};
use crate::win::Reply;
use super::Rect;

/// RECT の関数。
pub static APIS: [Api; 10] = [
    api!(User32, "SetRect", typed set_rect, crate::win::api::FirstUse::CALLED),
    api!(User32, "SetRectEmpty", typed set_rect_empty),
    api!(User32, "CopyRect", typed copy_rect),
    api!(User32, "InflateRect", typed inflate_rect),
    api!(User32, "OffsetRect", typed offset_rect),
    api!(User32, "IsRectEmpty", typed is_rect_empty),
    api!(User32, "UnionRect", typed union_rect),
    api!(User32, "IntersectRect", typed intersect_rect),
    api!(User32, "SubtractRect", typed subtract_rect),
    api!(User32, "EqualRect", typed equal_rect),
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

/// 空か: 幅か高さが 0 か負。
pub(super) const fn empty([l, t, r, b]: [i32; 4]) -> bool {
    r <= l || b <= t
}

/// 矩形を立てて TRUE。NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
fn set_rect(ctx: &mut Ctx<'_, '_, User>, (rect, l, t, r, b): (Va, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    if rect.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    write_rect_at(ctx, "SetRect", rect.get(), [l.0.cast_signed(), t.0.cast_signed(), r.0.cast_signed(), b.0.cast_signed()])?;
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
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Va, Coord, Coord), fn([i32; 4], i32, i32) -> [i32; 4]) -> Result<Reply, End>)]
fn transform(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (rect, dx, dy): (Va, Coord, Coord), op: fn([i32; 4], i32, i32) -> [i32; 4]) -> Result<Reply, End> {
    if rect.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let original = read_rect_at(ctx, api, rect.get())?;
    let out = op(original, dx.0.cast_signed(), dy.0.cast_signed());
    write_rect_at(ctx, api, rect.get(), out)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 後: 左右に dx、上下に dy だけ広げる。32 ビットで回り、逆転を直さない @test(exhaustive_rect_displacements)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) const fn inflate([l, t, r, b]: [i32; 4], dx: i32, dy: i32) -> [i32; 4] {
    [l.wrapping_sub(dx), t.wrapping_sub(dy), r.wrapping_add(dx), b.wrapping_add(dy)]
}

/// # 契約
/// - 後: 全体を dx・dy だけ平行移動する。32 ビットで回り、逆転を直さない @test(exhaustive_rect_displacements)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) const fn offset([l, t, r, b]: [i32; 4], dx: i32, dy: i32) -> [i32; 4] {
    [l.wrapping_add(dx), t.wrapping_add(dy), r.wrapping_add(dx), b.wrapping_add(dy)]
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
    Ok(Reply::Return(if empty(read_rect_at(ctx, "IsRectEmpty", rect.get())?) { TRUE } else { FALSE }))
}

/// 二つの矩形を両方とも読み終えてから結果を書き戻す。出力先と入力の番地が同じでもよい。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Va, Va, Va), fn([i32; 4], [i32; 4]) -> [i32; 4]) -> Result<Reply, End>)]
fn combine(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (dst, a, b): (Va, Va, Va), op: fn([i32; 4], [i32; 4]) -> [i32; 4]) -> Result<Reply, End> {
    if dst.get() == 0 || a.get() == 0 || b.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let first = read_rect_at(ctx, api, a.get())?;
    let second = read_rect_at(ctx, api, b.get())?;
    let out = op(first, second);
    write_rect_at(ctx, api, dst.get(), out)?;
    Ok(Reply::Return(u32::from(!empty(out))))
}

/// # 契約
/// - 後: 空でない入力を囲む最小の矩形。両方空なら 0 の矩形 @test(exhaustive_rect_sets)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn union(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    let [al, at, ar, ab] = a;
    let [bl, bt, br, bb] = b;
    match (empty(a), empty(b)) {
        (true, true) => [0; 4],
        (true, false) => b,
        (false, true) => a,
        (false, false) => [al.min(bl), at.min(bt), ar.max(br), ab.max(bb)],
    }
}

/// # 契約
/// - 後: 重なりの矩形。接するだけなら空で、空なら 0 の矩形 @test(exhaustive_rect_sets)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn intersection([al, at, ar, ab]: [i32; 4], [bl, bt, br, bb]: [i32; 4]) -> [i32; 4] {
    let overlap = [al.max(bl), at.max(bt), ar.min(br), ab.min(bb)];
    if empty(overlap) { [0; 4] } else { overlap }
}

/// # 契約
/// - 後: a から b を引いた点を囲む最小の矩形。a が初めから空ならそのまま、全部引かれたら 0 @test(exhaustive_rect_sets)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn difference(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    let overlap = intersection(a, b);
    if empty(overlap) {
        return a;
    }
    if overlap == a {
        return [0; 4];
    }
    // 端の帯が一辺を覆うときだけ、残る部分を囲む矩形が小さくなる。
    let [l, t, r, bottom] = a;
    let [ol, ot, right, ob] = overlap;
    if ot == t && ob == bottom {
        if ol == l {
            return [right, t, r, bottom];
        }
        if right == r {
            return [l, t, ol, bottom];
        }
    }
    if ol == l && right == r {
        if ot == t {
            return [l, ob, r, bottom];
        }
        if ob == bottom {
            return [l, t, r, ot];
        }
    }
    a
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
