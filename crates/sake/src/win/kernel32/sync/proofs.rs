//! クリティカルセクションの Kani ハーネス: 待つ・起こす口 (sake の SectionWait・SectionWake) と、
//! InitializeCriticalSectionAndSpinCount が SpinCount に置く値 (`given_spin`)。対象関数と入力範囲は
//! docs/proofs.tsv。構造体の他の欄と Windows 実機との照合は guest/spincount.c の縦断試験。

use super::{DEFAULT_SPIN, ExInit, SPIN_BITS, ex_request, given_spin, handed, waiters};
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

/// 全ての u32 で、上位 8 ビットは落とし、残りが 0 なら既定の印と回数。
#[kani::proof]
#[kani::unwind(1)]
fn given_spin_bits() {
    let spin: u32 = kani::any();
    let value = given_spin(spin);
    if spin & SPIN_BITS == 0 {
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
