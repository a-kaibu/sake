//! x87 の例外と比較の契約。

use sake_cpu::exec::{Exit, step};
use sake_cpu::inst::Trap;
use crate::contract::{Ram, fresh};

/// 隠していない例外を起こした x87 の命令は、FOP に命令の 2 バイト目までの下位 11 ビット (最初の D8〜DF の
/// 下位 3 ビットを上位に、ModRM を下位に) を残す。前置きのバイトは飛ばす。
#[test]
pub(super) fn unmasked_exceptions_record_the_opcode_after_prefixes() {
    // FLD1、FLDZ、CS: FDIVP ST(1), ST(0) (1 / 0 で ZE)。
    let mut ram = Ram::new(&[0xD9, 0xE8, 0xD9, 0xEE, 0x2E, 0xDE, 0xF9]);
    let mut cpu = fresh();
    cpu.fpu.set_control(0x037B);
    for _ in 0..3 {
        step(&mut cpu, &mut ram).unwrap();
    }
    assert_eq!(cpu.fpu.last_opcode, 0x6F9);
    assert_eq!(cpu.fpu.status() & 4, 4, "ZE が立つ");
}

/// 待つ x87 の命令は、隠していない例外が待っていれば始めずに #MF (待つ例外と SF を載せる) で止まり、状態を
/// 変えない。待たない命令 (FNSTSW・FNCLEX・FNINIT) は止まらない。制御語の隠しと状態語の例外のフラグ・SF の
/// 全ての組で確かめる。
#[test]
pub(super) fn x87_waits_raise_the_pending_float_error() {
    use sake_cpu::f80::Exceptions;
    use sake_cpu::fpu::FloatPending;
    // FWAIT、FLD1、FADD ST(0), ST(0) は待つ。FNSTSW AX、FNCLEX、FNINIT は待たない。
    let programs: [(&[u8], bool); 6] = [(&[0x9B], true), (&[0xD9, 0xE8], true), (&[0xD8, 0xC0], true), (&[0xDF, 0xE0], false), (&[0xDB, 0xE2], false), (&[0xDB, 0xE3], false)];
    for (code, waits) in programs {
        let mut ram = Ram::new(code);
        for masks in 0u16..0x40 {
            for flags in 0u16..0x80 {
                let mut cpu = fresh();
                cpu.fpu.set_control(0x0340 | masks);
                cpu.fpu.set_status(flags);
                let before = cpu;
                let unmasked = flags & !masks & 0x3F;
                let got = step(&mut cpu, &mut ram);
                if waits && unmasked != 0 {
                    let pending = FloatPending { unmasked: Exceptions::from_bits(unmasked), stack_fault: flags & 0x40 != 0 };
                    assert_eq!(got, Err(Exit::Trap(Trap::FloatError(pending))), "{code:02x?} 隠し {masks:#x} フラグ {flags:#x}");
                    assert_eq!(cpu, before);
                    assert_eq!(FloatPending::from_bits(pending.bits()), pending);
                } else {
                    assert!(got.is_ok(), "{code:02x?} 隠し {masks:#x} フラグ {flags:#x}: {got:?}");
                }
            }
        }
    }
}

/// 隠していない例外を起こした x87 の命令は、11 ビットの命令番号 (先頭のバイトの下位 3 ビット × 256 + 次の
/// バイト) を FOP に残す: 0xD9 の頁なら上位は 1、0xD8 の頁なら 0。
#[test]
pub(super) fn an_unmasked_x87_exception_records_the_eleven_bit_opcode() {
    for (code, expected) in [(&[0xD9, 0xC0][..], 0x1C0u16), (&[0xD8, 0xC0][..], 0xC0)] {
        let mut ram = Ram::new(code);
        let mut cpu = fresh();
        // IE (ビット 0) を隠さない制御語。空きのスタックで FLD/FADD ST(0), ST(0) は IE+SF を起こす。
        cpu.fpu.set_control(cpu.fpu.control() & !1);
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!(cpu.fpu.last_opcode, expected, "{code:02x?}");
    }
}

/// 比べる命令の NaN: FCOM・FCOMI は静かな NaN でも無効な演算 (IE) を立て、FUCOM・FUCOMI は立てない。
/// どれも順序が無い (C3・C2・C0 または ZF・PF・CF が全て 1)。
#[test]
pub(super) fn ordered_compares_signal_on_a_quiet_nan_and_unordered_do_not() {
    use sake_cpu::f80::F80;
    let quiet = F80 { significand: 0xC000_0000_0000_0000, sign_exponent: 0x7FFF };
    // FCOM ST(1)、FUCOM ST(1)、FCOMI ST, ST(1)、FUCOMI ST, ST(1)。
    let programs: [(&[u8], bool, bool); 4] = [(&[0xD8, 0xD1], true, false), (&[0xDD, 0xE1], false, false), (&[0xDB, 0xF1], true, true), (&[0xDB, 0xE9], false, true)];
    for (code, signals, eflags) in programs {
        let mut ram = Ram::new(code);
        let mut cpu = fresh();
        cpu.fpu.push(F80::ONE);
        cpu.fpu.push(quiet);
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!(cpu.fpu.status() & 1 != 0, signals, "{code:02x?}");
        if eflags {
            assert_eq!(cpu.flags.bits() & 0x45, 0x45, "{code:02x?}");
        } else {
            assert_eq!(cpu.fpu.status() & 0x4500, 0x4500, "{code:02x?}");
        }
    }
}
