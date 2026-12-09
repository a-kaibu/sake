//! user32 の RECT の関数 (guest/gdirect.golden で測った規則)。
//!
//! 矩形はゲストのメモリの 4 つの i32 (左・上・右・下)。幅か高さが 0 か負なら空。

use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, read_bytes, unsupported, write_guest};
use crate::win::{Env, Reply, Windows};

/// RECT の関数。
pub static APIS: [Api; 11] = [
    api!("user32", "SetRect", set_rect, 5),
    api!("user32", "SetRectEmpty", set_rect_empty, 1),
    api!("user32", "CopyRect", copy_rect, 2),
    api!("user32", "InflateRect", inflate_rect, 3),
    api!("user32", "OffsetRect", offset_rect, 3),
    api!("user32", "PtInRect", pt_in_rect, 3),
    api!("user32", "IsRectEmpty", is_rect_empty, 1),
    api!("user32", "UnionRect", union_rect, 3),
    api!("user32", "IntersectRect", intersect_rect, 3),
    api!("user32", "SubtractRect", subtract_rect, 3),
    api!("user32", "EqualRect", equal_rect, 2),
];

/// 矩形を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない矩形なら `End`
/// - 後: [左, 上, 右, 下]
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn read_rect_at(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<[i32; 4], End> {
    match read_bytes::<16>(win, env, at, addr)? {
        Ok(bytes) => {
            let word = |i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, i32::from_le_bytes);
            Ok([word(0), word(1), word(2), word(3)])
        }
        Err(_) => Err(unsupported(api, "読めない RECT")),
    }
}

/// 矩形を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない矩形なら `End`
/// - 後: 4 つの語を書く
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn write_rect_at(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32, rect: [i32; 4]) -> Result<(), End> {
    let bytes: Vec<u8> = rect.iter().flat_map(|v| v.to_le_bytes()).collect();
    if write_guest(win, env, at, addr, &bytes)?.is_err() {
        return Err(unsupported(api, "書けない RECT"));
    }
    Ok(())
}

/// 空か: 幅か高さが 0 か負。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 空なら true
/// - 変える: なし
/// - 失敗: 何も変えない
fn empty([l, t, r, b]: [i32; 4]) -> bool {
    r <= l || b <= t
}

/// # 契約
/// - 前: なし
/// - 拒む: 書けない RECT なら `End`
/// - 後: 矩形を立てて TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn set_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, l, t, r, b]: [u32; 5]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    write_rect_at(win, env, at, "SetRect", rect, [l.cast_signed(), t.cast_signed(), r.cast_signed(), b.cast_signed()])?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 書けない RECT なら `End`
/// - 後: 矩形を 0 にして TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn set_rect_empty(win: &mut Windows, env: &mut Env<'_>, at: At, [rect]: [u32; 1]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    write_rect_at(win, env, at, "SetRectEmpty", rect, [0, 0, 0, 0])?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 矩形を複写して TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn copy_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [dst, src]: [u32; 2]) -> Result<Reply, End> {
    if dst == 0 || src == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let rect = read_rect_at(win, env, at, "CopyRect", src)?;
    write_rect_at(win, env, at, "CopyRect", dst, rect)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 左右に dx・上下に dy だけ膨らませて TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn inflate_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, dx, dy]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "InflateRect";
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [l, t, r, b] = read_rect_at(win, env, at, API, rect)?;
    let (dx, dy) = (dx.cast_signed(), dy.cast_signed());
    let out = [l.wrapping_sub(dx), t.wrapping_sub(dy), r.wrapping_add(dx), b.wrapping_add(dy)];
    write_rect_at(win, env, at, API, rect, out)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: dx・dy だけずらして TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn offset_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, dx, dy]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "OffsetRect";
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [l, t, r, b] = read_rect_at(win, env, at, API, rect)?;
    let (dx, dy) = (dx.cast_signed(), dy.cast_signed());
    let out = [l.wrapping_add(dx), t.wrapping_add(dy), r.wrapping_add(dx), b.wrapping_add(dy)];
    write_rect_at(win, env, at, API, rect, out)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない RECT なら `End`
/// - 後: 点が入るか (左と上は含み右と下は含まない)。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn pt_in_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, x, y]: [u32; 3]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [l, t, r, b] = read_rect_at(win, env, at, "PtInRect", rect)?;
    let (x, y) = (x.cast_signed(), y.cast_signed());
    let inside = x >= l && x < r && y >= t && y < b;
    Ok(Reply::Return(if inside { TRUE } else { FALSE }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない RECT なら `End`
/// - 後: 幅か高さが 0 か負なら TRUE。NULL なら TRUE (実機で測った)
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn is_rect_empty(win: &mut Windows, env: &mut Env<'_>, at: At, [rect]: [u32; 1]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(TRUE));
    }
    Ok(Reply::Return(if empty(read_rect_at(win, env, at, "IsRectEmpty", rect)?) { TRUE } else { FALSE }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 2 つを囲む矩形を書いて TRUE (重ならなくても囲む — 実機で測った)。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn union_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [dst, a, b]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "UnionRect";
    if dst == 0 || a == 0 || b == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [al, at_, ar, ab] = read_rect_at(win, env, at, API, a)?;
    let [bl, bt, br, bb] = read_rect_at(win, env, at, API, b)?;
    write_rect_at(win, env, at, API, dst, [al.min(bl), at_.min(bt), ar.max(br), ab.max(bb)])?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: 重なりを書く。重なりが空 (接するだけも) なら 0 を書いて FALSE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn intersect_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [dst, a, b]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IntersectRect";
    if dst == 0 || a == 0 || b == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [al, at_, ar, ab] = read_rect_at(win, env, at, API, a)?;
    let [bl, bt, br, bb] = read_rect_at(win, env, at, API, b)?;
    let rect = [al.max(bl), at_.max(bt), ar.min(br), ab.min(bb)];
    if empty(rect) {
        write_rect_at(win, env, at, API, dst, [0, 0, 0, 0])?;
        return Ok(Reply::Return(FALSE));
    }
    write_rect_at(win, env, at, API, dst, rect)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けない RECT なら `End`
/// - 後: a から b を引いた残りを書く。残りが 2 つに分かれるときは a のまま (実機で測った)。
///   全部引かれるなら 0 を書いて FALSE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn subtract_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [dst, a, b]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SubtractRect";
    if dst == 0 || a == 0 || b == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let ra = read_rect_at(win, env, at, API, a)?;
    let rb = read_rect_at(win, env, at, API, b)?;
    let [al, at_, ar, ab] = ra;
    let [bl, bt, br, bb] = rb;
    // 重なり。無ければ a のまま。
    let overlap = [al.max(bl), at_.max(bt), ar.min(br), ab.min(bb)];
    if empty(overlap) || empty(ra) {
        write_rect_at(win, env, at, API, dst, ra)?;
        return Ok(Reply::Return(if empty(ra) { FALSE } else { TRUE }));
    }
    let [ol, ot, or_, ob] = overlap;
    // 重なりが a の一方の辺から反対の辺まで届くときだけ残りは 1 つの矩形。
    let full_height = ot == at_ && ob == ab;
    let full_width = ol == al && or_ == ar;
    let remaining = if full_height && full_width {
        None
    } else if full_height {
        // 左右のどちらかの帯が残る (両方残るときは a のまま — 実機の規則)。
        if ol == al {
            Some([or_, at_, ar, ab])
        } else if or_ == ar {
            Some([al, at_, ol, ab])
        } else {
            Some(ra)
        }
    } else if full_width {
        if ot == at_ {
            Some([al, ob, ar, ab])
        } else if ob == ab {
            Some([al, at_, ar, ot])
        } else {
            Some(ra)
        }
    } else {
        Some(ra)
    };
    match remaining {
        None => {
            write_rect_at(win, env, at, API, dst, [0, 0, 0, 0])?;
            Ok(Reply::Return(FALSE))
        }
        Some(rect) => {
            write_rect_at(win, env, at, API, dst, rect)?;
            Ok(Reply::Return(TRUE))
        }
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない RECT なら `End`
/// - 後: 4 つの欄が全て同じなら TRUE。NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読み書きするために借りる
fn equal_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [a, b]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "EqualRect";
    if a == 0 || b == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let ra = read_rect_at(win, env, at, API, a)?;
    let rb = read_rect_at(win, env, at, API, b)?;
    Ok(Reply::Return(if ra == rb { TRUE } else { FALSE }))
}
