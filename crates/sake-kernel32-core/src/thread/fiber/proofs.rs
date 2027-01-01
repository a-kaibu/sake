//! ファイバーのフラグの読み方・スタックの大きさの決め方・離れるファイバーの制御の値の証明。

use sake_pe::StackSizes;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;

use super::calls::{floats, sizes};
use super::{Floats, left_floats};

/// 範囲: ファイバーを作るフラグの全ての u32。
#[kani::proof]
#[kani::unwind(1)]
fn fiber_flags() {
    let flags: u32 = kani::any();
    match floats(Flags(flags)) {
        Ok(Some(kept)) => assert!(flags == 1 && kept.x87 == 0x27F && kept.sse == 0x1F80),
        Ok(None) => assert_eq!(flags, 0),
        Err(error) => assert!(flags > 1 && error == WinError::INVALID_PARAMETER),
    }
}

/// 範囲: ファイバーのスタックの確定と予約の大きさ、実行ファイルのヘッダの値の全ての u32。
#[kani::proof]
#[kani::unwind(1)]
fn fiber_stack_sizes() {
    let image = StackSizes { reserve: kani::any(), commit: kani::any() };
    let asked = StackSizes { reserve: kani::any(), commit: kani::any() };
    let made = sizes(image, asked);
    assert_eq!(made.reserve, if asked.reserve == 0 { image.reserve } else { asked.reserve });
    assert_eq!(made.commit, if asked.commit == 0 { image.commit } else { asked.commit });
}

/// 範囲: 離れるファイバーの持つ制御の値。持つかと x87・SSE の全ての値。
#[kani::proof]
#[kani::unwind(1)]
fn fiber_floats() {
    let kept: Option<Floats> = if kani::any() { Some(Floats { x87: kani::any(), sse: kani::any() }) } else { None };
    let now = Floats { x87: kani::any(), sse: kani::any() };
    let left = left_floats(kept, now);
    assert_eq!(left.is_some(), kept.is_some());
    assert!(left.is_none_or(|floats| floats == now));
}
