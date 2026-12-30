//! カーソルの表示の数と囲いの性質。

use sake_winapi::guest::Va;

use super::{clip_cursor, shown_after};

/// ShowCursor の表示の数は見せれば 1 増え、隠せば 1 減る (32 ビットで回る)。任意の数。
#[kani::proof]
#[kani::unwind(1)]
fn user_cursor_shown_after() {
    let count: i32 = kani::any();
    let show: bool = kani::any();
    let after = shown_after(count, show);
    assert_eq!(after, if show { count.wrapping_add(1) } else { count.wrapping_sub(1) });
    assert_eq!(shown_after(after, !show), count);
}

/// ClipCursor は囲いを解く NULL だけに答え、どの矩形の番地も受けない。
#[kani::proof]
#[kani::unwind(1)]
fn user_clip_release() {
    let rect: u32 = kani::any();
    assert_eq!(clip_cursor((), (Va::new(rect),)).is_ok(), rect == 0);
}
