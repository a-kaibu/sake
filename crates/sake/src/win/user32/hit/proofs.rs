//! WM_NCHITTEST の答えの分け方の証明。

use super::Hit;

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
