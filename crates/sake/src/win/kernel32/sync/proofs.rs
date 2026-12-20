//! クリティカルセクションの待つ・起こす口 (sake の SectionWait・SectionWake) の Kani ハーネス。対象関数と
//! 入力範囲は docs/proofs.tsv。

use super::{DEFAULT_SPIN, NO_DEBUG_INFO, RECORDS, contended_spin, handed, initial_image, record_at, record_image, unwaited, waiters};
use crate::win::cases::Kernel32Case;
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
    // 待つ前の SpinCount: 動的な印があり回る回数が 0 でなければ回る回数だけ一つ減り、印は残る。
    let spin: u32 = kani::any();
    match contended_spin(spin) {
        Ok(next) => assert!(spin & 0x0200_0000 != 0 && spin & 0x00FF_FFFF != 0 && next == spin - 1),
        Err(Kernel32Case::ForeignSectionFields) => assert!(spin & 0x0200_0000 == 0),
        Err(Kernel32Case::DynamicSpinCountAtZero) => assert!(spin & 0x0200_0000 != 0 && spin & 0x00FF_FFFF == 0),
        Err(_) => panic!("contended_spin の他の扱わない使い方"),
    }
    assert_eq!(contended_spin(DEFAULT_SPIN).ok(), Some(0x0200_07CF));
    // 初めて待ったセクションの記録: Type 0、CriticalSection、列のつなぎ、EntryCount 0、ContentionCount 1、Flags 0。
    let (cs, flink, blink): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let image = record_image(cs, flink, blink);
    let field = |at: usize| u32::from_le_bytes([image[at], image[at + 1], image[at + 2], image[at + 3]]);
    assert_eq!([field(0), field(4), field(8), field(12), field(16), field(20), field(24), field(28)], [0, cs, flink, blink, 0, 1, 0, 0]);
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
    // 記録の置き場: 列の頭 8 バイトの後に 32 バイトの記録が並び、記録の数を超える番号と 32 ビットを超えるアドレスは無い。
    let (pool, slot): (u32, u32) = (kani::any(), kani::any());
    let expected = if slot < RECORDS { u64::from(pool).checked_add(8 + u64::from(slot) * 32).and_then(|at| u32::try_from(at).ok()) } else { None };
    assert_eq!(record_at(pool, slot), expected);
}
