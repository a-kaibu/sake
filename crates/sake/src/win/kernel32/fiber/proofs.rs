//! ファイバーのフラグの読み方とスタックの大きさの決め方。切り替えの順・スレッド環境の欄・FLS・スタックの置き方と、Windows 実機との照合は guest/fiber.c の縦断試験。

use super::Floats;
use super::left_floats;

/// 範囲: 離れるファイバーの持つ制御の値。持つかと x87・SSE の全ての値。続けるときの読み込みを除く。
#[kani::proof]
#[kani::unwind(1)]
fn fiber_floats() {
    let kept: Option<Floats> = if kani::any() { Some(Floats { x87: kani::any(), sse: kani::any() }) } else { None };
    let now = Floats { x87: kani::any(), sse: kani::any() };
    let left = left_floats(kept, now);
    assert_eq!(left.is_some(), kept.is_some());
    assert!(left.is_none_or(|floats| floats == now));
}
