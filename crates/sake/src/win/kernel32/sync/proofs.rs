//! クリティカルセクションの待つ・起こす口 (sake の SectionWait・SectionWake) の Kani ハーネス。対象関数と
//! 入力範囲は docs/proofs.tsv。

use super::{DEFAULT_SPIN, NO_DEBUG_INFO, handed, initial_image, unwaited, waiters};
use kome::WaitOutcome;

/// 待つスレッドの数は LockCount の上位 30 ビットの 1 の補数で、下の 2 ビット (持ち主・起こしたスレッドの印) に
/// よらない。起こす合図を待った結果は、合図のときだけ戻る (woken は合図で 0 を返し、他は止める)。
#[kani::proof]
fn section_wait_and_wake() {
    let count: u32 = kani::any();
    kani::assume(count < 1 << 30);
    let low: u32 = kani::any::<u32>() & 3;
    assert_eq!(waiters(!(count << 2) & !3 | low), count);
    let index: u32 = kani::any();
    let (outcome, signaled) = match kani::any::<u8>() % 4 {
        0 => (WaitOutcome::Signaled { index }, true),
        1 => (WaitOutcome::AllSignaled, false),
        2 => (WaitOutcome::TimedOut, false),
        _ => (WaitOutcome::Interrupted, false),
    };
    assert_eq!(handed(outcome), signaled);
}

/// 初期化 (し直しも) が書く構造の欄は Windows 8 以降の形。初期化し直しと削除は、待つスレッドが待ったまま終わった
/// スレッドの他に無いときだけ前の合図を手放す (LockCount の下 2 ビットによらない)。
#[kani::proof]
fn section_init_and_delete() {
    let image = initial_image();
    let field = |at: usize| u32::from_le_bytes([image[at], image[at + 1], image[at + 2], image[at + 3]]);
    assert_eq!([field(0), field(4), field(8), field(12), field(16), field(20)], [NO_DEBUG_INFO, u32::MAX, 0, 0, 0, DEFAULT_SPIN]);
    let count: u32 = kani::any();
    kani::assume(count < 1 << 30);
    let low: u32 = kani::any::<u32>() & 3;
    let abandoned: u32 = kani::any();
    assert_eq!(unwaited(!(count << 2) & !3 | low, abandoned), count <= abandoned);
}
