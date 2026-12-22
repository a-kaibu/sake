//! ClipCursor の答えの証明。

/// ClipCursor は囲いを解く NULL だけに TRUE を答え、どの矩形の番地も受けない。
#[kani::proof]
#[kani::unwind(1)]
fn user_clip_release() {
    let rect: u32 = kani::any();
    assert_eq!(super::unclipped(rect), if rect == 0 { Some(1) } else { None });
}
