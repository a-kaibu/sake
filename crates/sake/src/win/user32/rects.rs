//! user32 の RECT の関数 (guest/gdirect.golden で測った規則)。
//!
//! 矩形はゲストのメモリの 4 つの i32 (左・上・右・下)。幅か高さが 0 か負なら空。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, read_rect_16, unsupported};
use crate::win::Reply;
use super::Rect;

/// RECT の関数。
pub static APIS: [Api; 10] = [
    api!(User32, "SetRect", set_rect, crate::win::api::FirstUse::CALLED),
    api!(User32, "SetRectEmpty", set_rect_empty),
    api!(User32, "CopyRect", copy_rect),
    api!(User32, "InflateRect", inflate_rect),
    api!(User32, "OffsetRect", offset_rect),
    api!(User32, "IsRectEmpty", is_rect_empty),
    api!(User32, "UnionRect", union_rect),
    api!(User32, "IntersectRect", intersect_rect),
    api!(User32, "SubtractRect", subtract_rect),
    api!(User32, "EqualRect", equal_rect),
];

/// 矩形を読む。
///
/// # 契約
/// - 拒む: 読めない矩形なら `End`
/// - 後: [左, 上, 右, 下]
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<[i32; 4], End>)]
fn read_rect_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<[i32; 4], End> {
    let at = ctx.at();
    match read_rect_16(ctx.core().process, ctx.env(), at, addr)? {
        Ok(words) => Ok(words),
        Err(_) => Err(unsupported(api, User32Case::UnreadableRect)),
    }
}

/// 矩形を書く。
///
/// # 契約
/// - 拒む: 書けない矩形なら `End`
/// - 後: 4 つの語を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, [i32; 4]) -> Result<(), End>)]
fn write_rect_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32, [left, top, right, bottom]: [i32; 4]) -> Result<(), End> {
    let at = ctx.at();
    let bytes = Rect { left, top, right, bottom }.bytes();
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &bytes).or_raise(at)?.is_err() {
        return Err(unsupported(api, User32Case::UnwritableRect));
    }
    Ok(())
}

/// 空か: 幅か高さが 0 か負。
///
/// # 契約
/// - 拒む: なし
/// - 後: 空なら true
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; 4]) -> bool)]
pub(super) const fn empty([l, t, r, b]: [i32; 4]) -> bool {
    r <= l || b <= t
}

/// # 契約
/// - 拒む: 書けない RECT なら `End`
/// - 後: 矩形を立てて TRUE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_rect(ctx: &mut Ctx<'_, '_, User>, (rect, l, t, r, b): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    write_rect_at(ctx, "SetRect", rect, [l.cast_signed(), t.cast_signed(), r.cast_signed(), b.cast_signed()])?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 書けない RECT なら `End`
/// - 後: 矩形を 0 にして TRUE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn set_rect_empty(ctx: &mut Ctx<'_, '_, User>, (rect,): (u32,)) -> Result<Reply, End> {
    let _at = ctx.at();
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    write_rect_at(ctx, "SetRectEmpty", rect, [0, 0, 0, 0])?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 矩形を複写して TRUE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn copy_rect(ctx: &mut Ctx<'_, '_, User>, (dst, src): (u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    if dst == 0 || src == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let rect = read_rect_at(ctx, "CopyRect", src)?;
    write_rect_at(ctx, "CopyRect", dst, rect)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 4 辺を変換して書き戻し TRUE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, [u32; 3], fn([i32; 4], i32, i32) -> [i32; 4]) -> Result<Reply, End>)]
fn transform(ctx: &mut Ctx<'_, '_, User>, api: &'static str, [rect, dx, dy]: [u32; 3], op: fn([i32; 4], i32, i32) -> [i32; 4]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let original = read_rect_at(ctx, api, rect)?;
    let out = op(original, dx.cast_signed(), dy.cast_signed());
    write_rect_at(ctx, api, rect, out)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 後: 左右に dx、上下に dy だけ広げる。32 ビットで回り、逆転を直さない @test(exhaustive_rect_displacements)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; 4], i32, i32) -> [i32; 4])]
pub(super) const fn inflate([l, t, r, b]: [i32; 4], dx: i32, dy: i32) -> [i32; 4] {
    [l.wrapping_sub(dx), t.wrapping_sub(dy), r.wrapping_add(dx), b.wrapping_add(dy)]
}

/// # 契約
/// - 後: 全体を dx・dy だけ平行移動する。32 ビットで回り、逆転を直さない @test(exhaustive_rect_displacements)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; 4], i32, i32) -> [i32; 4])]
pub(super) const fn offset([l, t, r, b]: [i32; 4], dx: i32, dy: i32) -> [i32; 4] {
    [l.wrapping_add(dx), t.wrapping_add(dy), r.wrapping_add(dx), b.wrapping_add(dy)]
}

/// # 契約
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 左右に dx・上下に dy だけ膨らませて TRUE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn inflate_rect(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    let _at = ctx.at();
    transform(ctx, "InflateRect", args, inflate)
}

/// # 契約
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: dx・dy だけずらして TRUE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn offset_rect(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    let _at = ctx.at();
    transform(ctx, "OffsetRect", args, offset)
}

/// # 契約
/// - 拒む: 読めない RECT なら `End`
/// - 後: 幅か高さが 0 か負なら TRUE。NULL なら TRUE (実機で測った)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn is_rect_empty(ctx: &mut Ctx<'_, '_, User>, (rect,): (u32,)) -> Result<Reply, End> {
    let _at = ctx.at();
    if rect == 0 {
        return Ok(Reply::Return(TRUE));
    }
    Ok(Reply::Return(if empty(read_rect_at(ctx, "IsRectEmpty", rect)?) { TRUE } else { FALSE }))
}

/// 二つの矩形を両方とも読み終えてから結果を書き戻す。出力先と入力の番地が同じでもよい。
///
/// # 契約
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 結果を書き、空なら FALSE。NULL があれば書かずに FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, [u32; 3], fn([i32; 4], [i32; 4]) -> [i32; 4]) -> Result<Reply, End>)]
fn combine(ctx: &mut Ctx<'_, '_, User>, api: &'static str, [dst, a, b]: [u32; 3], op: fn([i32; 4], [i32; 4]) -> [i32; 4]) -> Result<Reply, End> {
    if dst == 0 || a == 0 || b == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let first = read_rect_at(ctx, api, a)?;
    let second = read_rect_at(ctx, api, b)?;
    let out = op(first, second);
    write_rect_at(ctx, api, dst, out)?;
    Ok(Reply::Return(u32::from(!empty(out))))
}

/// # 契約
/// - 後: 空でない入力を囲む最小の矩形。両方空なら 0 の矩形 @test(exhaustive_rect_sets)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; 4], [i32; 4]) -> [i32; 4])]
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
#[flux_rs::spec(fn([i32; 4], [i32; 4]) -> [i32; 4])]
pub(super) fn intersection([al, at, ar, ab]: [i32; 4], [bl, bt, br, bb]: [i32; 4]) -> [i32; 4] {
    let overlap = [al.max(bl), at.max(bt), ar.min(br), ab.min(bb)];
    if empty(overlap) { [0; 4] } else { overlap }
}

/// # 契約
/// - 後: a から b を引いた点を囲む最小の矩形。a が初めから空ならそのまま、全部引かれたら 0 @test(exhaustive_rect_sets)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; 4], [i32; 4]) -> [i32; 4])]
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

/// # 契約
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 空でない入力を囲む矩形を書いて TRUE。両方空なら 0 を書いて FALSE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn union_rect(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    let _at = ctx.at();
    combine(ctx, "UnionRect", args, union)
}

/// # 契約
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 重なりを書く。重なりが空 (接するだけも) なら 0 を書いて FALSE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn intersect_rect(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    let _at = ctx.at();
    combine(ctx, "IntersectRect", args, intersection)
}

/// # 契約
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: a から b を引いた残りを囲む矩形を書く。初めから a が空ならそのまま FALSE。全部引かれるなら 0 を書いて FALSE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn subtract_rect(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    let _at = ctx.at();
    combine(ctx, "SubtractRect", args, difference)
}

/// # 契約
/// - 拒む: 読めない RECT なら `End`
/// - 後: 4 つの欄が全て同じなら TRUE。NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読み書きするために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn equal_rect(ctx: &mut Ctx<'_, '_, User>, (a, b): (u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    const API: &str = "EqualRect";
    if a == 0 || b == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let ra = read_rect_at(ctx, API, a)?;
    let rb = read_rect_at(ctx, API, b)?;
    Ok(Reply::Return(if ra == rb { TRUE } else { FALSE }))
}
