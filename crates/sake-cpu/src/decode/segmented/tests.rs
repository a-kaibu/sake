//! このモジュールの試験。

use super::*;
use crate::inst::{MemRef, Op};
use crate::state::Reg;

fn inst(bytes: &[u8]) -> SegInst {
    decode(bytes, 0x100, AddrSize::A16).unwrap()
}

fn memory(bytes: &[u8]) -> (SegReg, MemRef) {
    let inst = inst(bytes);
    let SegOp::Flat(Op::Mov { src: Value::Place(Place::Mem(mem)), .. }) = inst.op else { panic!("{bytes:02x?}: {inst:?}") };
    (inst.segment, mem)
}

/// 0x66・0x67 は、CS の既定と逆の幅を選ぶ。二度書いても戻らない。
#[test]
fn size_prefixes_select_the_other_width() {
    for (code, short) in [(AddrSize::A16, true), (AddrSize::A32, false)] {
        for (bytes, flips) in [(&[0x90u8, 0x50][1..], false), (&[0x66, 0x50], true), (&[0x66, 0x66, 0x50], true)] {
            let want = if short == flips { Width::W32 } else { Width::W16 };
            let SegOp::Push { width, .. } = decode(bytes, 0, code).unwrap().op else { panic!() };
            assert_eq!(width, want, "{code:?} {bytes:02x?}");
        }
    }
    assert_eq!(memory(&[0x8B, 0x07]).1.addr, AddrSize::A16);
    assert_eq!(memory(&[0x67, 0x8B, 0x07]).1.addr, AddrSize::A32);
    // 0x66 の無い 0F 6F は MMX、ある 0F 6F は SSE2 (既定の幅が 16 ビットでも)。
    assert!(matches!(inst(&[0x0F, 0x6F, 0xC1]).op, SegOp::Flat(Op::Mmx(_))));
    assert!(matches!(inst(&[0x66, 0x0F, 0x6F, 0xC1]).op, SegOp::Flat(Op::Sse(_))));
}

/// 基底が BP・EBP・ESP のオペランドは SS、他は DS。指標の EBP は数えない。接頭辞が勝つ。
#[test]
fn the_default_segment_follows_the_base_register() {
    for rm in 0..8u8 {
        for (mode, disp) in [(0u8, 0usize), (1, 1), (2, 2)] {
            let bytes = [0x8B, (mode << 6) | rm, 0, 0];
            let stack = matches!((mode, rm), (_, 2 | 3) | (1 | 2, 6));
            let len = if (mode, rm) == (0, 6) { 4 } else { 2 + disp };
            assert_eq!((memory(&bytes).0, usize::from(inst(&bytes).len)), (if stack { SegReg::Ss } else { SegReg::Ds }, len), "{bytes:02x?}");
            assert_eq!(memory(&[&[0x26][..], &bytes].concat()).0, SegReg::Es);
        }
    }
    assert_eq!(memory(&[0x67, 0x8B, 0x04, 0x24]).0, SegReg::Ss);
    assert_eq!(memory(&[0x67, 0x8B, 0x45, 0]).0, SegReg::Ss);
    assert_eq!(memory(&[0x67, 0x8B, 0x04, 0x28]).0, SegReg::Ds);
    assert_eq!(memory(&[0x67, 0x8B, 0x05, 0, 0, 0, 0]).0, SegReg::Ds);
}

/// 分岐先は命令の終わりからの相対で、16 ビットなら 2^16 で回る。
#[test]
fn near_targets_wrap_at_the_operand_width() {
    let target = |bytes: &[u8], eip| {
        let op = decode(bytes, eip, AddrSize::A16).unwrap().op;
        let (SegOp::Jmp { target: Target::Direct(to), .. } | SegOp::Call { target: Target::Direct(to), .. } | SegOp::Jcc { target: to, .. } | SegOp::Loop { target: to, .. }) = op else {
            panic!("{op:?}")
        };
        to
    };
    let cases: [(&[u8], u32, u32); 8] = [
        (&[0xEB, 0xFE], 0x100, 0x100),
        (&[0xE9, 0xFF, 0xFF], 0, 2),
        (&[0xEB, 0x80], 0, 0xFF82),
        (&[0x66, 0xEB, 0x80], 0, 0xFFFF_FF83),
        (&[0x66, 0xE8, 0x00, 0x00, 0x01, 0x00], 0, 0x1_0006),
        (&[0x74, 0x7F], 0xFFF0, 0x71),
        (&[0x0F, 0x84, 0x10, 0x00], 0xFFF0, 0x04),
        (&[0xE2, 0x02], 0xFFFE, 2),
    ];
    for (bytes, eip, expected) in cases {
        assert_eq!(target(bytes, eip), expected, "{bytes:02x?} ({eip:x})");
    }
}

/// 形の変わる命令に LOCK を付けると定義されていない命令になり、同じ表の RMW の命令には付けられる。
#[test]
fn lock_is_refused_on_reshaped_instructions() {
    assert_eq!(decode(&[0xF0, 0x50], 0, AddrSize::A16), Err(DecodeError::Invalid));
    assert_eq!(decode(&[0xF0, 0x8B, 0x07], 0, AddrSize::A16), Err(DecodeError::Invalid));
    assert_eq!(inst(&[0xF0, 0x01, 0x07]).atomicity, Atomicity::Locked);
    assert_eq!(inst(&[0x87, 0x07]).atomicity, Atomicity::Locked);
    assert_eq!(inst(&[0x50]).atomicity, Atomicity::Plain);
}

#[test]
fn register_numbers_do_not_leak_into_the_stack_segment() {
    // ModRM がレジスタの形なら、BP の番号でもセグメントは変わらない。
    assert_eq!(inst(&[0x8B, 0xC5]).segment, SegReg::Ds);
    assert_eq!(inst(&[0x58]).op, SegOp::Pop { width: Width::W16, dst: Place::Reg(RegRef::low(Width::W16, Reg::Eax)) });
}
