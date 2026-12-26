//! クリティカルセクションの回る回数と待つスレッドの数の Kani ハーネス。

use super::{DEFAULT_SPIN, ExInit, Request, SPIN_MASK, SpinChange, SpinSet, Waiting, contended_spin, ex_request, given_spin, set_spin, unwaited, waiters};

/// 待つスレッドの数は LockCount の上位 30 ビットの 1 の補数で、下の 2 ビット (持ち主・起こしたスレッドの印) に
/// よらない。
#[kani::proof]
#[kani::unwind(1)]
fn section_wait_and_wake() {
    let count: u32 = kani::any();
    kani::assume(count < 1 << 30);
    let low: u32 = kani::any::<u32>() & 3;
    assert_eq!(waiters(!(count << 2) & !3 | low), count);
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
    assert_eq!(unwaited(Waiting { lock_count: !(count << 2) & !3 | low, abandoned }), count <= abandoned);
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
    let answer = ex_request(Request { spin, flags });
    assert_eq!(answer, ex_request(Request { spin, flags: flags & 0xFF00_0000 }));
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
    let SpinSet { field: new, returned } = set_spin(SpinChange { old, value });
    assert_eq!(new & 0xFF00_0000, old & 0xFF00_0000);
    assert_eq!(new & 0x00FF_FFFF, value & 0x00FF_FFFF);
    assert_eq!(returned, old & 0x00FF_FFFF);
}
