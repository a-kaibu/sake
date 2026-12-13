//! user32 の RECT の関数 (guest/gdirect.golden で測った規則)。
//!
//! 矩形はゲストのメモリの 4 つの i32 (左・上・右・下)。幅か高さが 0 か負なら空。

use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, read_rect_16, write_guest};
use crate::win::{Env, Reply, Windows};
use super::Rect;

/// RECT の関数。
pub static APIS: [Api; 10] = [
    api!("user32", "SetRect", set_rect, 5),
    api!("user32", "SetRectEmpty", set_rect_empty, 1),
    api!("user32", "CopyRect", copy_rect, 2),
    api!("user32", "InflateRect", inflate_rect, 3),
    api!("user32", "OffsetRect", offset_rect, 3),
    api!("user32", "IsRectEmpty", is_rect_empty, 1),
    api!("user32", "UnionRect", union_rect, 3),
    api!("user32", "IntersectRect", intersect_rect, 3),
    api!("user32", "SubtractRect", subtract_rect, 3),
    api!("user32", "EqualRect", equal_rect, 2),
];

/// 矩形を読む。読めなければ access violation の答え (`Err` の返事)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ access violation の答え — 実機は NULL だけを確かめ、
///   他の番地はそのまま読んで例外になる (membad プローブ)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn read_rect_at(win: &Windows, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<[i32; 4], Reply>, End> {
    read_rect_16(win, env, at, addr)
}

/// 矩形を書く。書けなければ access violation の答え (`Err` の返事)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 4 つの語を書く。書けなければ access violation の答え (membad プローブ — 読み取り専用の
///   ページへの書き込みは例外になる)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn write_rect_at(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, [left, top, right, bottom]: [i32; 4]) -> Result<Result<(), Reply>, End> {
    let bytes = Rect { left, top, right, bottom }.bytes();
    write_guest(win, env, at, addr, &bytes)
}

/// 空か: 幅か高さが 0 か負。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 空なら true
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn empty([l, t, r, b]: [i32; 4]) -> bool {
    r <= l || b <= t
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。書けない RECT は access violation の答え
/// - 後: 矩形を立てて TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn set_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, l, t, r, b]: [u32; 5]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if let Err(reply) = write_rect_at(win, env, at, rect, [l.cast_signed(), t.cast_signed(), r.cast_signed(), b.cast_signed()])? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。書けない RECT は access violation の答え
/// - 後: 矩形を 0 にして TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn set_rect_empty(win: &mut Windows, env: &mut Env<'_>, at: At, [rect]: [u32; 1]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if let Err(reply) = write_rect_at(win, env, at, rect, [0, 0, 0, 0])? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めないか書けない RECT は access violation の答え
/// - 後: 矩形を複写して TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn copy_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [dst, src]: [u32; 2]) -> Result<Reply, End> {
    if dst == 0 || src == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let rect = match read_rect_at(win, env, at, src)? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = write_rect_at(win, env, at, dst, rect)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めないか書けない RECT は access violation の答え
/// - 後: 4 辺を変換して書き戻し TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn transform(win: &Windows, env: &mut Env<'_>, at: At, [rect, dx, dy]: [u32; 3], op: fn([i32; 4], i32, i32) -> [i32; 4]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let original = match read_rect_at(win, env, at, rect)? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    let out = op(original, dx.cast_signed(), dy.cast_signed());
    if let Err(reply) = write_rect_at(win, env, at, rect, out)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 後: 左右に dx、上下に dy だけ広げる。32 ビットで回り、逆転を直さない @test(exhaustive_rect_displacements)
pub(super) const fn inflate([l, t, r, b]: [i32; 4], dx: i32, dy: i32) -> [i32; 4] {
    [l.wrapping_sub(dx), t.wrapping_sub(dy), r.wrapping_add(dx), b.wrapping_add(dy)]
}

/// # 契約
/// - 前: なし
/// - 後: 全体を dx・dy だけ平行移動する。32 ビットで回り、逆転を直さない @test(exhaustive_rect_displacements)
pub(super) const fn offset([l, t, r, b]: [i32; 4], dx: i32, dy: i32) -> [i32; 4] {
    [l.wrapping_add(dx), t.wrapping_add(dy), r.wrapping_add(dx), b.wrapping_add(dy)]
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めないか書けない RECT は access violation の答え
/// - 後: 左右に dx・上下に dy だけ膨らませて TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn inflate_rect(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    transform(win, env, at, args, inflate)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めないか書けない RECT は access violation の答え
/// - 後: dx・dy だけずらして TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn offset_rect(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    transform(win, env, at, args, offset)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めない RECT は access violation の答え
/// - 後: 幅か高さが 0 か負なら TRUE。NULL なら TRUE (実機で測った)
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn is_rect_empty(win: &mut Windows, env: &mut Env<'_>, at: At, [rect]: [u32; 1]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let words = match read_rect_at(win, env, at, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Return(if empty(words) { TRUE } else { FALSE }))
}

/// 二つの矩形を両方とも読み終えてから結果を書き戻す。出力先と入力の番地が同じでもよい。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めないか書けない RECT は access violation の答え
/// - 後: 結果を書き、空なら FALSE。NULL があれば書かずに FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn combine(win: &Windows, env: &mut Env<'_>, at: At, [dst, a, b]: [u32; 3], op: fn([i32; 4], [i32; 4]) -> [i32; 4]) -> Result<Reply, End> {
    if dst == 0 || a == 0 || b == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let first = match read_rect_at(win, env, at, a)? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    let second = match read_rect_at(win, env, at, b)? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    let out = op(first, second);
    if let Err(reply) = write_rect_at(win, env, at, dst, out)? {
        return Ok(reply);
    }
    Ok(Reply::Return(u32::from(!empty(out))))
}

/// # 契約
/// - 前: なし
/// - 後: 空でない入力を囲む最小の矩形。両方空なら 0 の矩形 @test(exhaustive_rect_sets)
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
/// - 前: なし
/// - 後: 重なりの矩形。接するだけなら空で、空なら 0 の矩形 @test(exhaustive_rect_sets)
pub(super) fn intersection([al, at, ar, ab]: [i32; 4], [bl, bt, br, bb]: [i32; 4]) -> [i32; 4] {
    let overlap = [al.max(bl), at.max(bt), ar.min(br), ab.min(bb)];
    if empty(overlap) { [0; 4] } else { overlap }
}

/// # 契約
/// - 前: なし
/// - 後: a から b を引いた点を囲む最小の矩形。a が初めから空ならそのまま、全部引かれたら 0 @test(exhaustive_rect_sets)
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
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めないか書けない RECT は access violation の答え
/// - 後: 空でない入力を囲む矩形を書いて TRUE。両方空なら 0 を書いて FALSE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn union_rect(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    combine(win, env, at, args, union)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めないか書けない RECT は access violation の答え
/// - 後: 重なりを書く。重なりが空 (接するだけも) なら 0 を書いて FALSE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn intersect_rect(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    combine(win, env, at, args, intersection)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めないか書けない RECT は access violation の答え
/// - 後: a から b を引いた残りを囲む矩形を書く。初めから a が空ならそのまま FALSE。全部引かれるなら 0 を書いて FALSE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn subtract_rect(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    combine(win, env, at, args, difference)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`。読めない RECT は access violation の答え
/// - 後: 4 つの欄が全て同じなら TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn equal_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [a, b]: [u32; 2]) -> Result<Reply, End> {
    if a == 0 || b == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let ra = match read_rect_at(win, env, at, a)? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    let rb = match read_rect_at(win, env, at, b)? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Return(if ra == rb { TRUE } else { FALSE }))
}
