//! SetRect・SetRectEmpty・CopyRect・InflateRect・OffsetRect・IsRectEmpty・UnionRect・IntersectRect・SubtractRect・EqualRect。
//!
//! 矩形はゲストのメモリの 4 つの i32 (左・上・右・下)。幅か高さが 0 か負なら空。読めない・書けない矩形は扱わない。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_geom::{Point, Rect};
use sake_winapi::args::Coord;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{difference, empty, inflate, intersection, offset, union};
use crate::cases::User32Case;

/// 扱わない使い方の止まり方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `at` の矩形。
fn read(guest: &mut Guest<'_>, at: Va) -> Result<Rect<i32>, Halt> {
    let Ok(bytes) = guest.read::<16>(at).or_fault()? else { return Err(refused(User32Case::UnreadableRect)) };
    let (words, _) = bytes.as_chunks::<4>();
    let [left, top, right, bottom] = <[[u8; 4]; 4]>::try_from(words).map_err(|_| refused(User32Case::UnreadableRect))?.map(i32::from_le_bytes);
    Ok(Rect { left, top, right, bottom })
}

/// `at` へ矩形を書く。
fn write(guest: &mut Guest<'_>, at: Va, Rect { left, top, right, bottom }: Rect<i32>) -> Result<(), Halt> {
    let bytes = [left, top, right, bottom].map(i32::to_le_bytes);
    let Ok(()) = guest.write(at, bytes.as_flattened()).or_fault()? else { return Err(refused(User32Case::UnwritableRect)) };
    Ok(())
}

/// TRUE か FALSE の答え。
const fn answer(yes: bool) -> Result<Answer, Halt> {
    Ok(Answer::new(if yes { TRUE } else { FALSE }))
}

/// 矩形を立てて TRUE。NULL なら FALSE。
///
/// # 契約
/// - 後: 4 つの欄を書く @test(the_edges_written_are_the_arguments)
pub fn set_rect(mut guest: Guest<'_>, (rect, left, top, right, bottom): (Va, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    if rect.get() == 0 {
        return answer(false);
    }
    write(&mut guest, rect, Rect { left: left.0, top: top.0, right: right.0, bottom: bottom.0 })?;
    answer(true)
}

/// 矩形を 0 にして TRUE。NULL なら FALSE。
///
/// # 契約
/// - 後: 4 つの欄は 0 @test(the_edges_written_are_the_arguments)
pub fn set_rect_empty(mut guest: Guest<'_>, (rect,): (Va,)) -> Result<Answer, Halt> {
    if rect.get() == 0 {
        return answer(false);
    }
    write(&mut guest, rect, Rect::default())?;
    answer(true)
}

/// 矩形を複写して TRUE。NULL なら FALSE。
///
/// # 契約
/// - 後: 読んだ矩形をそのまま書く @test(the_edges_written_are_the_arguments)
pub fn copy_rect(mut guest: Guest<'_>, (to, from): (Va, Va)) -> Result<Answer, Halt> {
    if to.get() == 0 || from.get() == 0 {
        return answer(false);
    }
    let rect = read(&mut guest, from)?;
    write(&mut guest, to, rect)?;
    answer(true)
}

/// 4 辺を変換して書き戻し TRUE。NULL なら FALSE。
fn transform(mut guest: Guest<'_>, (rect, dx, dy): (Va, Coord, Coord), op: fn(Rect<i32>, Point<i32>) -> Rect<i32>) -> Result<Answer, Halt> {
    if rect.get() == 0 {
        return answer(false);
    }
    let original = read(&mut guest, rect)?;
    write(&mut guest, rect, op(original, Point { x: dx.0, y: dy.0 }))?;
    answer(true)
}

/// 左右に dx・上下に dy だけ膨らませて TRUE。NULL なら FALSE。
///
/// # 契約
/// - 後: [`inflate`] を書き戻す @test(the_shapes_match_the_pure_rules)
pub fn inflate_rect(guest: Guest<'_>, args: (Va, Coord, Coord)) -> Result<Answer, Halt> {
    transform(guest, args, inflate)
}

/// dx・dy だけずらして TRUE。NULL なら FALSE。
///
/// # 契約
/// - 後: [`offset`] を書き戻す @test(the_shapes_match_the_pure_rules)
pub fn offset_rect(guest: Guest<'_>, args: (Va, Coord, Coord)) -> Result<Answer, Halt> {
    transform(guest, args, offset)
}

/// 幅か高さが 0 か負なら TRUE。NULL なら TRUE (実機で測った)。
///
/// # 契約
/// - 後: [`empty`] か NULL なら TRUE @test(the_shapes_match_the_pure_rules)
pub fn is_rect_empty(mut guest: Guest<'_>, (rect,): (Va,)) -> Result<Answer, Halt> {
    if rect.get() == 0 {
        return answer(true);
    }
    let rect = read(&mut guest, rect)?;
    answer(empty(rect))
}

/// 二つの矩形を両方とも読み終えてから結果を書き戻す。出力先と入力の番地が同じでもよい。答えは結果が空でないか。
fn combine(mut guest: Guest<'_>, (to, first, second): (Va, Va, Va), op: fn(Rect<i32>, Rect<i32>) -> Rect<i32>) -> Result<Answer, Halt> {
    if to.get() == 0 || first.get() == 0 || second.get() == 0 {
        return answer(false);
    }
    let first = read(&mut guest, first)?;
    let second = read(&mut guest, second)?;
    let out = op(first, second);
    write(&mut guest, to, out)?;
    answer(!empty(out))
}

/// 空でない入力を囲む矩形を書いて TRUE。両方空なら 0 を書いて FALSE。NULL なら FALSE。
///
/// # 契約
/// - 後: [`union`] を書く @test(the_shapes_match_the_pure_rules)
pub fn union_rect(guest: Guest<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    combine(guest, args, union)
}

/// 重なりを書く。重なりが空 (接するだけも) なら 0 を書いて FALSE。NULL なら FALSE。
///
/// # 契約
/// - 後: [`intersection`] を書く @test(the_shapes_match_the_pure_rules)
pub fn intersect_rect(guest: Guest<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    combine(guest, args, intersection)
}

/// a から b を引いた残りを囲む矩形を書く。初めから a が空ならそのまま FALSE。全部引かれるなら 0 を書いて FALSE。NULL なら FALSE。
///
/// # 契約
/// - 後: [`difference`] を書く @test(the_shapes_match_the_pure_rules)
pub fn subtract_rect(guest: Guest<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    combine(guest, args, difference)
}

/// 4 つの欄が全て同じなら TRUE。NULL なら FALSE。
///
/// # 契約
/// - 後: 読んだ二つが等しいか @test(the_edges_written_are_the_arguments)
pub fn equal_rect(mut guest: Guest<'_>, (first, second): (Va, Va)) -> Result<Answer, Halt> {
    if first.get() == 0 || second.get() == 0 {
        return answer(false);
    }
    let first = read(&mut guest, first)?;
    let second = read(&mut guest, second)?;
    answer(first == second)
}
