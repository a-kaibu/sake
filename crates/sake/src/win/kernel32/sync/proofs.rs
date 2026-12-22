//! クリティカルセクションの Kani ハーネス: 待つ・起こす口 (sake の SectionWait・SectionWake) と、
//! InitializeCriticalSectionAndSpinCount が SpinCount に置く値 (`given_spin`)。対象関数と入力範囲は
//! docs/proofs.tsv。構造体の他の欄と Windows 実機との照合は guest/spincount.c の縦断試験。

use super::{DEFAULT_SPIN, ExInit, NO_DEBUG_INFO, RECORDS, SPIN_MASK, contended, ex_request, given_spin, handed, record_at, record_image, section_image, unwaited, waiters};
use crate::win::cases::Kernel32Case;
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
    // 待つ前の SpinCount: 動的な印があれば回る回数だけ一つ減って印は残り、無ければ変わらない。記録は NO_DEBUG_INFO の
    // 印が無いときだけ付く。受けるのは、回る回数が 0 でなく、上位の印がその二つだけの値。
    let spin: u32 = kani::any();
    let (marks, turns) = (spin >> 24, spin & 0x00FF_FFFF);
    let answer = contended(spin);
    assert_eq!(answer.is_ok(), marks <= 3 && turns != 0);
    match answer {
        Ok(next) => {
            assert_eq!(next.spin, if marks & 2 != 0 { spin - 1 } else { spin });
            assert_eq!(next.recorded, marks & 1 == 0);
        }
        Err(Kernel32Case::DynamicSpinCountAtZero) => assert!(marks & 2 != 0 && turns == 0),
        Err(Kernel32Case::ContendedResourceSection) => assert!(marks & 8 != 0 && marks & 0xF4 == 0),
        Err(Kernel32Case::ForeignSectionFields) => assert!(marks & 0xF4 != 0 || marks < 2 && turns == 0),
        Err(_) => panic!("contended の他の扱わない使い方"),
    }
    // 初めて待ったセクションの記録: Type 0、CriticalSection、列のつなぎ、EntryCount 0、ContentionCount 1、Flags 0。
    let (cs, flink, blink): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let image = record_image(cs, flink, blink);
    let field = |at: usize| u32::from_le_bytes([image[at], image[at + 1], image[at + 2], image[at + 3]]);
    assert_eq!([field(0), field(4), field(8), field(12), field(16), field(20), field(24), field(28)], [0, cs, flink, blink, 0, 1, 0, 0]);
}

/// 初期化 (し直しも) が書く構造の欄は Windows 8 以降の形。初期化し直しと削除は、待つスレッドが待ったまま終わった
/// スレッドの他に無いときだけ前の合図を手放す (LockCount の下 2 ビットによらない)。
#[kani::proof]
#[kani::unwind(33)]
fn section_init_and_delete() {
    let image = section_image(DEFAULT_SPIN);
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
