//! WM_NCHITTEST の答えの分け方の証明。

use super::{Fate, Hit};

/// WM_NCHITTEST の答えの分け方: HTTRANSPARENT (-1) だけが次のウィンドウへ移る `Transparent`、HTCLIENT (1) だけが `Client`。
#[kani::proof]
#[kani::unwind(1)]
fn user_hit_results() {
    let result: u32 = kani::any();
    let hit = Hit::of(result);
    assert_eq!(hit == Hit::Transparent, result == u32::MAX);
    assert_eq!(hit == Hit::Client, result == 1);
    assert_eq!(hit.code(), result);
}

/// 任意の当たり: WM_SETCURSOR を送らないのは下へ通すものだけで、捨てるのは下へ通すものと、ホイールでない HTNOWHERE (0) と HTERROR (-2)。
#[kani::proof]
#[kani::unwind(1)]
fn user_hit_fate() {
    let result: u32 = kani::any();
    let wheel: bool = kani::any();
    let hit = Hit::of(result);
    assert_eq!(hit.sets_cursor(), result != u32::MAX);
    assert_eq!(hit.fate(wheel) == Fate::Discard, result == u32::MAX || (!wheel && (result == 0 || result == u32::MAX - 1)));
}
