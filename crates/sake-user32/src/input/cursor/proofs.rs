//! ClipCursor の答えの証明。

/// ClipCursor は囲いを解く NULL だけに TRUE を答え、どの矩形の番地も受けない。
#[kani::proof]
#[kani::unwind(1)]
fn user_clip_release() {
    let rect: u32 = kani::any();
    assert_eq!(super::unclipped(rect), if rect == 0 { Some(1) } else { None });
}

/// どの表示の数とカーソルでも、負の数は見えない答え (0, 0)、0 以上は今のカーソルの見える答え (1, ハンドル) で、カーソルの無い 0 以上は断る。
#[kani::proof]
#[kani::unwind(1)]
fn user_cursor_sight() {
    let count: i32 = kani::any();
    let cursor: Option<u32> = kani::any();
    let words = super::sight(count, cursor.map(super::Hcursor)).map(super::Sight::words);
    let expected = match cursor {
        _ if count < 0 => Some((0, 0)),
        Some(cursor) => Some((1, cursor)),
        None => None,
    };
    assert_eq!(words, expected);
}
