//! カーソルの表示の数と今のカーソルと動ける範囲 (user32 の `ShowCursor`・`GetCursor`・`ClipCursor`・`GetCursorInfo`)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Bool32;
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;

/// カーソルの表示の数の始め (Windows 実機 guest/showcursor.golden: 最初の ShowCursor(FALSE) は -2)。
pub const FIRST_SHOWN: i32 = -1;

/// ShowCursor の後の表示の数: 見せるなら 1 増やし、隠すなら 1 減らす (32 ビットで回る)。
///
/// # 契約
/// - 後: `show` なら `count + 1`、他は `count - 1` (32 ビットで回る) @kani(user_cursor_shown_after)
#[must_use]
pub const fn shown_after(count: i32, show: bool) -> i32 {
    if show { count.wrapping_add(1) } else { count.wrapping_sub(1) }
}

/// `ShowCursor(show)`。`count` は呼んだスレッドの表示の数。
///
/// # 契約
/// - 後: 表示の数を [`shown_after`] で変えて新しい数を返す。最後のエラーは変えない (Windows 実機 guest/showcursor.golden) @test(the_count_is_the_answer) @test(sake::guests showcursor::the_default_host_matches_windows)
pub const fn show_cursor(count: &mut i32, (show,): (Bool32,)) -> Result<Answer, Halt> {
    *count = shown_after(*count, show.0 != 0);
    Ok(Answer::new(count.cast_unsigned()))
}

/// `GetCursor()`。`current` は呼んだスレッドの今のカーソル。
///
/// # 契約
/// - 後: 今のカーソル、無ければ NULL @test(the_current_cursor_is_answered) @test(sake::guests cursor::the_default_host_matches_windows)
pub fn get_cursor(current: Option<u32>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(current.absent(Absent::Unset, 0)))
}

/// `ClipCursor(rect)`: カーソルの動ける範囲。範囲を狭める長方形は受けないので、いつも画面の全体。
///
/// # Errors
///
/// NULL でない長方形は扱わない。
///
/// # 契約
/// - 後: NULL は範囲を画面の全体にして TRUE。最後のエラーは変えない @test(only_releasing_the_clip_answers) @test(sake::guests dxutwin::the_default_host_matches_windows)
pub fn clip_cursor((): (), (rect,): (Va,)) -> Result<Answer, Halt> {
    if rect.get() != 0 {
        return Err(Halt::Refused(Case::from(User32Case::ClipCursorRect)));
    }
    Ok(Answer::new(TRUE))
}

/// 下にこのアプリのウィンドウがあるときの、そのスレッドの表示の数と今のカーソル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 表示の数。
    pub count: i32,
    /// 今のカーソル。
    pub current: Option<u32>,
}

/// `GetCursorInfo` の借りる状態。
pub struct Info<'a> {
    /// カーソルの位置。
    pub at: Point<i32>,
    /// カーソルの下のウィンドウのスレッドのカーソル。下にこのアプリのウィンドウが無ければ `None`。
    pub under: Option<Shown>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// CURSORINFO の flags と hCursor。
///
/// # 契約
/// - 拒む: 下のスレッドの数が 0 以上で今のカーソルが無ければ (測っていない) `None`
/// - 後: 下にウィンドウが無いか数が負なら (0, 0)、他は (`CURSOR_SHOWING`, 今のカーソル) @kani(user_cursor_sight) @test(sake::guests japan::cursorinfo::the_japanese_host_matches_windows)
#[must_use]
pub const fn sight(under: Option<Shown>) -> Option<(u32, u32)> {
    /// `CURSOR_SHOWING`。
    const SHOWING: u32 = 1;
    match under {
        None => Some((0, 0)),
        Some(Shown { count, .. }) if count < 0 => Some((0, 0)),
        Some(Shown { current: Some(cursor), .. }) => Some((SHOWING, cursor)),
        Some(Shown { current: None, .. }) => None,
    }
}

/// CURSORINFO の大きさ。
const CURSORINFO_LEN: u32 = 20;

const fn untouchable(halt: Halt) -> Result<Answer, Halt> {
    match halt {
        Halt::Fault(fault) => Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), FALSE)),
        other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_)) => Err(other),
    }
}

/// `GetCursorInfo`: 画面のカーソルの様子と位置。
///
/// Windows 実機 (マウスの無い 808、guest/cursorinfo.ja-golden): カーソルの下がこのアプリのウィンドウなら、そのスレッドの表示の数
/// (`ShowCursor`) が 0 以上のときだけ見える。下にこのアプリのウィンドウが無ければ、このアプリの表示の数に関わらず見えない。
/// 答えの構造体の `cbSize` は 0 に書き換わる。
///
/// # Errors
///
/// 見えるカーソルが無いスレッドのウィンドウの上。
///
/// # 契約
/// - 後: 20 でない `cbSize` は何も書かずに `ERROR_INVALID_PARAMETER` で FALSE、触れられない構造体は [`WinError::of_buffer`] で FALSE。他は (0, flags, hCursor, x, y) を書いて TRUE で、最後のエラーは変えない @test(the_cursor_is_told) @test(sake::guests japan::cursorinfo::the_japanese_host_matches_windows)
pub fn get_cursor_info(mut view: Info<'_>, (info,): (Va,)) -> Result<Answer, Halt> {
    let [size] = match view.guest.words::<1>(info) {
        Ok(words) => words,
        Err(halt) => return untouchable(halt),
    };
    if size != CURSORINFO_LEN {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let (flags, cursor) = sight(view.under).ok_or(Halt::Refused(Case::from(User32Case::NoCursorOverWindow)))?;
    let words = [0, flags, cursor, view.at.x.cast_unsigned(), view.at.y.cast_unsigned()];
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    match view.guest.write(info, &bytes) {
        Ok(()) => Ok(Answer::new(TRUE)),
        Err(halt) => untouchable(halt),
    }
}
