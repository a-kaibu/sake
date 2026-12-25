//! 計測の印の答えの証明。Windows 実機との照合は guest/d3d9perf.c の縦断試験。

use super::{Mark, NO_LEVEL};

/// 計測の道具を探すのは最初の D3DPERF_EndEvent だけで、探す前に答えるのは D3DPERF_EndEvent と DebugSetMute だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_marker_answers() {
    let sought: bool = kani::any();
    assert_eq!(Mark::End.answer(sought), Some((NO_LEVEL, !sought)));
    assert_eq!(Mark::Mute.answer(sought), Some((0, false)));
    assert_eq!(Mark::Begin.answer(sought), if sought { Some((NO_LEVEL, false)) } else { None });
    assert_eq!(Mark::Other.answer(sought), if sought { Some((0, false)) } else { None });
}
