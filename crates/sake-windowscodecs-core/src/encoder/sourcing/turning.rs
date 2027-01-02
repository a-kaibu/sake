//! 向きを変える設定 (BitmapTransform) のある WriteSource。
//!
//! 全て Windows 実機 (guest/wicencturn.golden) で測った。
//! - 矩形は向きを変えた後の源の絵の中の位置。
//! - 裏返すだけの向きは、大きさと矩形の決まりがそのまま。
//! - 縦と横を入れ替える向きは SetSize の大きさを見ず、絵は向きを変えた源の大きさになる。矩形を渡すと Windows が異常終了するので、
//!   源の全体だけを書く。

use std::borrow::Cow;

use sake_image::Turn;
use sake_image::{Format, Rect, Size};
use sake_winapi::step::Halt;

use super::convert::Convert;
use super::{Asked, Job, mismatched, sized as plain_sized, unmeasured};

/// 呼び出しの矩形が指す、向きを変えた後の源の大きさ。`given` は矩形を渡されたか。
///
/// # 契約
/// - 拒む: 入れ替える向きの矩形は止まる
/// - 後: 入れ替える向きは縦横を入れ替えた大きさ @test(a_turned_picture_takes_its_size_from_the_source)
pub(super) fn view(turn: Option<Turn>, given: bool, source: Size) -> Result<Size, Halt> {
    if given && turn.is_some_and(Turn::swaps) {
        return Err(unmeasured());
    }
    Ok(match turn {
        Some(turn) => turn.size(source),
        None => source,
    })
}

/// 絵の大きさ。
///
/// # 契約
/// - 後: 入れ替える向きは矩形 (向きを変えた源の全体) の大きさ、ほかは SetSize の大きさか矩形の大きさ @test(a_turned_picture_takes_its_size_from_the_source)
pub(super) fn sized(turn: Option<Turn>, set: Option<Size>, asked: Asked) -> Result<Size, Halt> {
    plain_sized(set.filter(|_| !turn.is_some_and(Turn::swaps)), asked)
}

/// 書く行の数と、源から一度に読む行の数。`left` は絵に残る行の数。
///
/// # 契約
/// - 後: 向きを変えないなら一行ずつ、変えるなら書く行の全て @test(turned_rows_are_read_at_once)
pub(super) fn counted(turn: Option<Turn>, part: Rect, left: u32) -> (u32, u32) {
    let rows = part.size.height.min(left);
    (rows, if turn.is_some() { rows } else { 1 })
}

/// `job` が次に読む源の矩形。`source` は源の大きさ、`width` は絵の幅。
///
/// # 契約
/// - 拒む: 向きを変えた源からはみ出せば `None`
/// - 後: 向きを変えた源の次の行を見せる、源の矩形 @test(turned_rows_are_read_at_once)
pub(super) fn read(job: Job, source: Size, width: u32) -> Option<Rect> {
    let shown = Rect { x: job.left, y: job.top, size: Size { width, height: job.lines } };
    match job.turn {
        Some(turn) => turn.source(source, shown),
        None => Some(shown),
    }
}

/// 読んだ源の画素 `read` の向きを変え、幅 `width` で一行 `row` バイトの書き出す行にする。
pub(super) fn rows(job: Job, from: Format, convert: Convert, (width, row): (u32, usize), read: &[u8]) -> Result<Vec<u8>, Halt> {
    let shown = Size { width, height: job.lines };
    let pixels = match job.turn {
        Some(turn) => Cow::Owned(turn.pixels(from, turn.size(shown), read)),
        None => Cow::Borrowed(read),
    };
    let stride = pixels.len().checked_div(sake_num::host_len(job.lines)).ok_or_else(mismatched)?;
    let mut out = vec![0; row.saturating_mul(sake_num::host_len(job.lines))];
    for (out, line) in out.chunks_exact_mut(row.max(1)).zip(pixels.chunks_exact(stride.max(1))) {
        convert.row(width, line, out)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
