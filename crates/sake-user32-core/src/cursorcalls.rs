//! カーソルの表示の数と今のカーソルと動ける範囲 (user32 の `ShowCursor`・`GetCursor`・`ClipCursor`)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Bool32;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::TRUE;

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
