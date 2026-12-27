//! クリティカルセクションの Kani ハーネス: 起こす合図の待機の結果と、ゲストのメモリの構造の形。
//! Windows 実機との照合は guest/spincount.c の縦断試験。

use super::handed;
use super::shape::Shape;
use crate::win::word::Word;
use kome::WaitOutcome;
use sake_kernel32_core::critical::{Placed, RECORDS, Slot};

/// 起こす合図を待った結果は、合図のときだけ戻る (woken は合図で 0 を返し、他は止める)。
#[kani::proof]
#[kani::unwind(33)]
fn section_wake_handed() {
    let index: u32 = kani::any();
    let (outcome, signaled) = match kani::any::<u8>() % 4 {
        0 => (WaitOutcome::Signaled { index }, true),
        1 => (WaitOutcome::AllSignaled, false),
        2 => (WaitOutcome::TimedOut, false),
        _ => (WaitOutcome::Interrupted, false),
    };
    assert_eq!(handed(outcome), signaled);
}

/// 欄の位置は Windows の構造体の通り。記録は置き場の列の頭の後ろに隙間なく並び、番号とアドレスは互いに決まる。記録の数を超える番号と
/// 32 ビットを超えるアドレスは無い。
#[kani::proof]
#[kani::unwind(29)]
fn section_shape() {
    let word: Word = kani::any();
    let shape = Shape::of(word);
    let fields = [shape.lock_count(), shape.spin_count(), shape.blink(), shape.links(), shape.contentions(), shape.record_len(), shape.pool().bytes()];
    let expected = match word {
        Word::Narrow => [4, 20, 4, 8, 20, 32, 0x9000],
        Word::Wide => [8, 32, 8, 16, 36, 48, 0xD000],
    };
    assert_eq!(fields, expected);
    let (pool, slot): (u32, u32) = (kani::any(), kani::any());
    let at = shape.pool().record_at(Slot { pool, slot });
    let len = u64::from(shape.record_len());
    let sum = u64::from(pool) + u64::from(shape.links()) + u64::from(slot) * len;
    assert_eq!(at, if slot < RECORDS { u32::try_from(sum).ok() } else { None });
    if let Some(at) = at {
        assert!(sum + len <= u64::from(pool) + u64::from(shape.pool().bytes()));
        assert_eq!(shape.pool().slot_of(Placed { pool, address: at }), Some(slot));
    }
}

/// 初期化 (し直しも) が書く構造は Windows 8 以降の形。初めて待ったセクションの記録は、Type 0、CriticalSection、列のつなぎ、
/// EntryCount 0、ContentionCount 1、Flags 0。削除と返した記録は同じ長さの 0。
#[kani::proof]
#[kani::unwind(49)]
fn section_images() {
    let (spin, cs, flink, blink): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let narrow = Shape::of(Word::Narrow);
    let wide = Shape::of(Word::Wide);
    let field = |image: &[u8], at: usize| u32::from_le_bytes([image[at], image[at + 1], image[at + 2], image[at + 3]]);
    let section = narrow.section(spin);
    assert_eq!([0, 4, 8, 12, 16, 20].map(|at| field(&section, at)), [u32::MAX, u32::MAX, 0, 0, 0, spin]);
    let section = wide.section(spin);
    assert_eq!([0, 4, 8, 12, 16, 20, 24, 28, 32, 36].map(|at| field(&section, at)), [u32::MAX, u32::MAX, u32::MAX, 0, 0, 0, 0, 0, spin, 0]);
    let record = narrow.record(cs, flink, blink);
    assert_eq!([0, 4, 8, 12, 16, 20, 24, 28].map(|at| field(&record, at)), [0, cs, flink, blink, 0, 1, 0, 0]);
    let record = wide.record(cs, flink, blink);
    assert_eq!([0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44].map(|at| field(&record, at)), [0, 0, cs, 0, flink, 0, blink, 0, 0, 1, 0, 0]);
    assert_eq!([narrow.section(spin).len(), wide.section(spin).len(), narrow.record(cs, flink, blink).len(), wide.record(cs, flink, blink).len()], [24, 40, 32, 48]);
    assert_eq!([narrow.deleted().len(), wide.deleted().len(), narrow.cleared().len(), wide.cleared().len()], [24, 40, 32, 48]);
    assert!([narrow.deleted(), wide.deleted(), narrow.cleared(), wide.cleared()].iter().all(|image| image.iter().all(|byte| *byte == 0)));
}
