//! クリティカルセクションの Kani ハーネス: 待つ・起こす口 (sake の SectionWait・SectionWake) と、
//! InitializeCriticalSectionAndSpinCount が SpinCount に置く値 (`given_spin`)。
//! 構造体の他の欄と Windows 実機との照合は guest/spincount.c の縦断試験。

use super::shape::{RECORDS, Shape};
use super::{DEFAULT_SPIN, ExInit, SPIN_MASK, contended_spin, ex_request, given_spin, handed, set_spin, unwaited, waiters};
use crate::win::word::Word;
use kome::WaitOutcome;

/// 待つスレッドの数は LockCount の上位 30 ビットの 1 の補数で、下の 2 ビット (持ち主・起こしたスレッドの印) に
/// よらない。起こす合図を待った結果は、合図のときだけ戻る (woken は合図で 0 を返し、他は止める)。
#[kani::proof]
#[kani::unwind(33)]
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
    // 待つ前の SpinCount: 動的な印があり回る回数が 100 より多ければ回る回数だけ一つ減り、印は残る。他は変わらない。
    let spin: u32 = kani::any();
    let next = contended_spin(spin);
    if spin & 0x0200_0000 != 0 && spin & 0x00FF_FFFF > 100 {
        assert_eq!(next, spin - 1);
        assert_eq!(next & 0xFF00_0000, spin & 0xFF00_0000);
    } else {
        assert_eq!(next, spin);
    }
    kani::cover!(next != spin, "減る");
    assert_eq!(contended_spin(DEFAULT_SPIN), 0x0200_07CF);
}

/// 初期化し直しと削除は、待つスレッドが待ったまま終わったスレッドの他に無いときだけ前の合図を手放す (LockCount の下 2 ビットによらない)。
#[kani::proof]
#[kani::unwind(1)]
fn section_init_and_delete() {
    let count: u32 = kani::any();
    kani::assume(count < 1 << 30);
    let low: u32 = kani::any::<u32>() & 3;
    let abandoned: u32 = kani::any();
    assert_eq!(unwaited(!(count << 2) & !3 | low, abandoned), count <= abandoned);
}

/// 欄の位置は Windows の構造体の通り。記録は置き場の列の頭の後ろに隙間なく並び、番号とアドレスは互いに決まる。記録の数を超える番号と
/// 32 ビットを超えるアドレスは無い。
#[kani::proof]
#[kani::unwind(29)]
fn section_shape() {
    let word: Word = kani::any();
    let shape = Shape(word);
    let fields = [shape.lock_count(), shape.spin_count(), shape.blink(), shape.links(), shape.contentions(), shape.record_len(), shape.pool_len()];
    let expected = match word {
        Word::Narrow => [4, 20, 4, 8, 20, 32, 0x9000],
        Word::Wide => [8, 32, 8, 16, 36, 48, 0xD000],
    };
    assert_eq!(fields, expected);
    let (pool, slot): (u32, u32) = (kani::any(), kani::any());
    let at = shape.record_at(pool, slot);
    let len = u64::from(shape.record_len());
    let sum = u64::from(pool) + u64::from(shape.links()) + u64::from(slot) * len;
    assert_eq!(at, if slot < RECORDS { u32::try_from(sum).ok() } else { None });
    if let Some(at) = at {
        assert!(sum + len <= u64::from(pool) + u64::from(shape.pool_len()));
        assert_eq!(shape.slot_of(pool, at), Some(slot));
    }
}

/// 初期化 (し直しも) が書く構造は Windows 8 以降の形。初めて待ったセクションの記録は、Type 0、CriticalSection、列のつなぎ、
/// EntryCount 0、ContentionCount 1、Flags 0。削除と返した記録は同じ長さの 0。
#[kani::proof]
#[kani::unwind(49)]
fn section_images() {
    let (spin, cs, flink, blink): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let narrow = Shape(Word::Narrow);
    let wide = Shape(Word::Wide);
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

/// 全ての u32 で、上位 8 ビットは落とし、残りが 0 なら既定の印と回数。
#[kani::proof]
#[kani::unwind(1)]
fn given_spin_bits() {
    let spin: u32 = kani::any();
    let value = given_spin(spin);
    if spin & SPIN_MASK == 0 {
        assert_eq!(value, DEFAULT_SPIN);
    } else {
        assert_eq!(value, spin & 0x00FF_FFFF);
    }
    assert!(value != 0);
}

/// InitializeCriticalSectionEx: 回る回数が 24 ビットを超えるか旗の上の 3 ビットが立てば断り、断らない旗のうち
/// 下の 24 ビットは答えを変えない。書く SpinCount の下の 24 ビットは渡した回数 (0 か DYNAMIC_SPIN なら 2000)、
/// 上の 8 ビットは旗の NO_DEBUG_INFO と RESOURCE_TYPE に、既定の回数のときの DYNAMIC_SPIN の印を足したもの。
#[kani::proof]
#[kani::unwind(1)]
fn critical_section_ex_rules() {
    let spin: u32 = kani::any();
    let flags: u32 = kani::any();
    let answer = ex_request(spin, flags);
    assert_eq!(answer, ex_request(spin, flags & 0xFF00_0000));
    if spin > 0x00FF_FFFF || flags >= 0x2000_0000 || flags & 0x1100_0000 == 0x1100_0000 {
        assert_eq!(answer, ExInit::Invalid);
        return;
    }
    match answer {
        ExInit::Invalid => panic!("断らない回数と旗を断った"),
        ExInit::Static => assert!(flags & 0x0400_0000 != 0),
        ExInit::ForcedDebugInfo => assert!(flags & 0x1400_0000 == 0x1000_0000),
        ExInit::Fields(count) => {
            assert!(flags & 0x1400_0000 == 0);
            let dynamic = flags & 0x0200_0000 != 0 || spin == 0;
            assert_eq!(count & 0x00FF_FFFF, if dynamic { DEFAULT_SPIN & 0x00FF_FFFF } else { spin });
            let marks = (flags & 0x0900_0000) | if dynamic { 0x0200_0000 } else { 0 };
            assert_eq!(count & 0xFF00_0000, marks);
        }
    }
}

/// 回る回数の設定は欄の上の 8 ビットを残し、前の下の 24 ビットを返す。
#[kani::proof]
#[kani::unwind(1)]
fn critical_section_set_spin() {
    let (old, value): (u32, u32) = (kani::any(), kani::any());
    let (new, returned) = set_spin(old, value);
    assert_eq!(new & 0xFF00_0000, old & 0xFF00_0000);
    assert_eq!(new & 0x00FF_FFFF, value & 0x00FF_FFFF);
    assert_eq!(returned, old & 0x00FF_FFFF);
}
