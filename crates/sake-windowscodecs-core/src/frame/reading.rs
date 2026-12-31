//! 写す前に、Windows の読み手が流れを読むところを読む。

use std::ops::Range;

use sake_image::{Container, Reading, Reads, Rect, Shrink};

use super::*;
use crate::decoder::state::{Progress, Turn, turn_of};
use crate::seek::Stretch;

/// GIF と JPEG を一度に読むバイト数。
const BLOCK: usize = 4096;

/// ファイルの `range` を流れから読み直す。
///
/// # Errors
///
/// 作ったときの中身と違えば `ChangedFile`。
///
/// # 契約
/// - 後: 流れの位置は `range` の終わりかファイルの終わり。読むと最後のエラーを変える流れなら変わる @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake_windowscodecs_core::frame::tests::a_reread_leaves_the_stream_at_the_end_of_the_range)
/// - 失敗: 変えうる host — 流れを読んだ後で止まる
pub fn again<H: Frames>(host: &mut H, this: u32, range: Range<u64>) -> Result<(), Stopped<H::Error>> {
    let decoding = held(host, this)?;
    let (tap, base, data) = (decoding.tap, decoding.base, Rc::clone(&decoding.data));
    let within = |at: u64| match usize::try_from(at) {
        Ok(at) => at.min(data.len()),
        Err(core::num::TryFromIntError { .. }) => data.len(),
    };
    let known = data.get(within(range.start)..within(range.end)).absent_default(Absent::PastEnd);
    host.place(tap, Stretch { start: base, size: u64::MAX }.position(range.start)).map_err(Stopped::Host)?;
    let len = u32::try_from(known.len()).map_err(|_| Stopped::Broken("流れから読み直す長さ"))?;
    let bytes = host.pull(tap, len).map_err(Stopped::Host)?;
    if bytes == known { Ok(()) } else { Err(WindowscodecsCase::ChangedFile.into()) }
}

/// 流れの位置を、このデコーダーだけが知る所にする。
fn adrift<H: Frames>(host: &mut H, this: u32, reader: u32) -> Stepped<H, ()> {
    let tap = shown(host, this)?.0.tap;
    host.cast_off(tap, reader).map_err(Stopped::Host)
}

/// 流れの位置が、前に読み終えた所のままであること。
pub(super) fn unmoved<H: Frames>(host: &mut H, this: u32) -> Stepped<H, ()> {
    let decoding = held(host, this)?;
    let (tap, left) = (decoding.tap, decoding.left);
    if host.spot(tap).map_err(Stopped::Host)? == left { Ok(()) } else { Err(WindowscodecsCase::ChangedFile.into()) }
}

/// 続きの塊を読んだか分からない写し: 読めば変わる最後のエラーが、変わっても同じであること。
fn perhaps<H: Frames>(host: &mut H, this: u32) -> Stepped<H, ()> {
    let tap = shown(host, this)?.0.tap;
    if host.resets_error(tap).map_err(Stopped::Host)? && host.last_error().map_err(Stopped::Host)? != 0 {
        return Err(WindowscodecsCase::ReadCount.into());
    }
    Ok(())
}

/// 前の続きを、どこまで読んだか分からないまま写した。絵の終わりまで写したなら、ファイルの中身を確かめる。
fn went_on<H: Frames>(host: &mut H, this: u32, all: bool) -> Stepped<H, ()> {
    unmoved(host, this)?;
    perhaps(host, this)?;
    if all {
        again(host, this, 0..u64::MAX)?;
    }
    let reader = shown(host, this)?.0.reader;
    adrift(host, this, reader)
}

/// 絵の矩形を写す前に、Windows の読み手が流れを読むところを読む。
///
/// # Errors
///
/// 読んだ中身が作ったときと違うか、続きを読むのに流れの位置が動いていれば `ChangedFile`、途中から始まる JPEG の戻りは `EmbeddedJpeg`。
///
/// # 契約
/// - 後: 見える行の番目。流れの位置と最後のエラーは Windows と同じ。測っていない位置は読み手だけが知る所にする @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicrooms::the_default_host_matches_windows) @test(sake_windowscodecs_core::frame::tests::a_changed_stream_stops_the_copy)
pub fn caught_up<H: Frames>(host: &mut H, this: u32, (rect, shrink): (Rect, Shrink), (reads, all): (Reads, bool)) -> Result<Vec<u32>, Stopped<H::Error>> {
    let (decoding, number) = shown(host, this)?;
    let before = decoding.copied.get(&number).copied();
    let (container, reader, turn) = (decoding.file.container, decoding.reader, turn_of(before, shrink, rect.y));
    let len = decoding.data.len();
    if container == Container::Png && !decoding.roomy {
        held(host, this)?.roomy = true;
        host.take_room().map_err(Stopped::Host)?;
    }
    match reads {
        Reads::Lines { .. } => {
            for y in lines(rect) {
                let (start, end) = reads.line(y).ok_or(Stopped::Broken("絵の行の場所"))?;
                again(host, this, start..end)?;
            }
        }
        Reads::Once => {
            if turn == Turn::First {
                again(host, this, 0..u64::MAX)?;
            }
        }
        Reads::Ahead { end } => match (turn, end) {
            (Turn::First | Turn::Back, Some(end)) => again(host, this, 0..end)?,
            (Turn::First | Turn::Back, None) => {
                again(host, this, 0..u64::MAX)?;
                adrift(host, this, reader)?;
            }
            (Turn::On, Some(_)) => {}
            (Turn::On, None) => went_on(host, this, all)?,
        },
        Reads::Blocks { .. } => {
            if container == Container::Jpeg && turn == Turn::Back && shown(host, this)?.0.base != 0 {
                return Err(WindowscodecsCase::EmbeddedJpeg.into());
            }
            match turn {
                Turn::First | Turn::On if len <= BLOCK => {}
                // 全てを一度に写すなら、二つ目の塊から後を必ず読む。
                Turn::First if rect.y == 0 && all => {
                    unmoved(host, this)?;
                    again(host, this, 0..u64::MAX)?;
                    adrift(host, this, reader)?;
                }
                Turn::First | Turn::On => went_on(host, this, all)?,
                Turn::Back => {
                    again(host, this, 0..u64::MAX)?;
                    if len > BLOCK {
                        adrift(host, this, reader)?;
                    }
                }
            }
        }
    }
    let before = if turn == Turn::On { before } else { None };
    let (seen, progress) = before.absent(Absent::Unset, Progress { shrink, reading: Reading::default() }).seen(reads, rect);
    let tap = shown(host, this)?.0.tap;
    let left = host.spot(tap).map_err(Stopped::Host)?;
    let decoding = held(host, this)?;
    decoding.left = left;
    decoding.copied.insert(number, progress);
    Ok(seen)
}
