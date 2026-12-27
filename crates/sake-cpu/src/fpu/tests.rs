//! このモジュールの試験。

use crate::state::Masked;
use super::*;

#[test]
fn x87_parts_round_trip() {
    let mut fpu = Fpu::with_control(0x027F);
    fpu.push(F80::ONE);
    fpu.set_status_bits(Masked { mask: C1 | C3 | 0x20, value: C1 | 0x20 });
    let parts = fpu.parts();
    let mut other = Fpu { last_opcode: 0x123, last_data: 0x456, ..Fpu::INIT };
    other.set_parts(parts);
    assert_eq!(Fpu { last_opcode: 0, last_data: 0, ..other }, fpu);
    assert_eq!((other.last_opcode, other.last_data), (0x123, 0x456));
    // 範囲の外のビットは落とす。
    other.set_parts(Parts { top: 0xF9, status: 0xFFFF, control: 0xFFFF, ..parts });
    assert_eq!((other.top(), other.status() & !(7 << 11), other.control()), (1, KEPT, CONTROL | CONTROL_FIXED));
}

#[test]
fn fpu_registers_follow_the_stack_top() {
    let mut fpu = Fpu::with_control(0xFFFF);
    assert_eq!(fpu.control(), CONTROL | CONTROL_FIXED);
    fpu.set_control(0);
    assert_eq!(fpu.control(), CONTROL_FIXED);
    // 隠していない例外のフラグが立てば ES。
    fpu.set_status_bits(Masked { mask: 0xFFFF, value: 0x01 });
    assert!(fpu.pending());
    fpu.set_status_bits(Masked { mask: EXCEPTIONS, value: 0 });
    assert!(!fpu.pending());
    fpu.set_status_bits(Masked { mask: C0 | C3, value: C3 });
    assert_eq!(fpu.status() & CONDITIONS, C3);
    // ST(i) は TOP からの相対。空きの印は物理的なレジスタごと。
    fpu.set_st(1, F80::ONE);
    assert_eq!((fpu.st(1), fpu.st(0)), (Some(F80::ONE), None));
    fpu.rotate(1);
    assert_eq!((fpu.top(), fpu.st(0)), (1, Some(F80::ONE)));
    fpu.free(0);
    assert_eq!((fpu.st(0), fpu.raw(0)), (None, F80::ONE));
    fpu.rotate(7);
    assert_eq!(fpu.top(), 0);
    // FNINIT はレジスタの中身を残す。
    fpu.set_st(1, F80::ONE);
    fpu.init();
    assert_eq!((fpu.top(), fpu.st(1), fpu.raw(1), fpu.control()), (0, None, F80::ONE, CONTROL_INIT));
}

/// 空きの印は物理的な番号ごとに別の一つのビットで、状態語を書けば TOP はビット 11 から 13 から読み、
/// 持つビットはそのまま残る。
#[test]
fn empty_bits_and_the_top_field_are_per_register() {
    for physical in 0..8u8 {
        assert_eq!(bit(physical), 1u8 << physical);
    }
    let mut fpu = Fpu::INIT;
    for top in 0..8u16 {
        for other in [0u16, KEPT, !(7 << 11)] {
            fpu.set_status((top << 11) | other);
            assert_eq!(u16::from(fpu.top()), top);
            assert_eq!(fpu.status() & KEPT, other & KEPT);
        }
    }
}
