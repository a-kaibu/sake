//! このモジュールの試験。

use sake_isa::Access;
use super::*;
use crate::inst::AddrSize;

#[test]
fn segment_numbers_follow_the_encoding() {
    for (at, reg) in SegReg::ALL.into_iter().enumerate() {
        let bits = u8::try_from(at).unwrap();
        assert_eq!(SegReg::from_bits(bits), Some(reg));
        assert_eq!(SegReg::from_bits(bits | 0xF8), Some(reg));
    }
    assert_eq!((SegReg::from_bits(6), SegReg::from_bits(7)), (None, None));
}

#[test]
fn segment_registers_read_back_what_was_written() {
    let mut segments = Segments::all(Segment::real(0));
    for (at, reg) in SegReg::ALL.into_iter().enumerate() {
        segments.set(reg, Segment::real(u16::try_from(at).unwrap() + 1));
    }
    for (at, reg) in SegReg::ALL.into_iter().enumerate() {
        assert_eq!(usize::from(segments.get(reg).selector), at + 1);
    }
    assert_eq!([segments.es, segments.cs, segments.ss, segments.ds, segments.fs, segments.gs].map(|segment| segment.selector), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn real_segments_are_sixteen_times_the_selector() {
    let segment = Segment::real(0xFFFF);
    assert_eq!((segment.base, segment.limit), (0xF_FFF0, 0xFFFF));
    // 1 MiB を超える最後の 64 KiB (HMA) にも届く。
    assert_eq!(segment.linear(Reach { offset: 0xFFFF, len: 1 }, Access::Write), Some(0x10_FFEF));
    let wide = Segment { limit: u32::MAX, ..segment };
    assert_eq!(select_real(0x1234, wide), Segment { selector: 0x1234, base: 0x1_2340, ..wide });
    let cpu = SegCpu::real(Start { selector: 0x1000, ip: 0x20 });
    assert_eq!((cpu.cpu.eip, cpu.segments.cs.base, cpu.segments.ss.base, cpu.holds_interrupts), (0x20, 0x1_0000, 0x1_0000, false));
}

/// 上限と権利の表 (Intel SDM 3 巻の 5.3・5.5)。
#[test]
fn segment_limits_and_rights_refuse_the_same_accesses_as_the_manual() {
    let make = |limit, size, rights| Segment { selector: 0, base: 0x1000, limit, size, rights };
    let data = make(0x0FFF, AddrSize::A16, Rights::Data { writable: true, down: false });
    assert_eq!(data.linear(Reach { offset: 0x0FFE, len: 2 }, Access::Read), Some(0x1FFE));
    assert_eq!(data.linear(Reach { offset: 0x0FFF, len: 2 }, Access::Read), None);
    assert_eq!(data.linear(Reach { offset: u32::MAX, len: 2 }, Access::Read), None);
    // 下へ伸びる形: 上限の次から、16 ビットなら 0xFFFF、32 ビットなら 0xFFFF_FFFF まで。
    let down = make(0x0FFF, AddrSize::A16, Rights::Data { writable: true, down: true });
    assert_eq!(down.linear(Reach { offset: 0x0FFF, len: 1 }, Access::Write), None);
    assert_eq!(down.linear(Reach { offset: 0x1000, len: 1 }, Access::Write), Some(0x2000));
    assert_eq!(down.linear(Reach { offset: 0xFFFF, len: 1 }, Access::Write), Some(0x1_0FFF));
    assert_eq!(down.linear(Reach { offset: 0xFFFF, len: 2 }, Access::Write), None);
    assert_eq!(Segment { size: AddrSize::A32, ..down }.linear(Reach { offset: 0x1_0000, len: 4 }, Access::Write), Some(0x1_1000));
    assert_eq!(Segment { limit: u32::MAX, ..down }.linear(Reach { offset: u32::MAX, len: 1 }, Access::Read), None);
    let allowed = |rights| [Access::Read, Access::Write, Access::Execute].map(|touch| make(0xFFFF, AddrSize::A16, rights).linear(Reach { offset: 0, len: 1 }, touch).is_some());
    assert_eq!(allowed(Rights::Data { writable: false, down: false }), [true, false, true]);
    assert_eq!(allowed(Rights::Code { readable: true }), [true, false, true]);
    assert_eq!(allowed(Rights::Code { readable: false }), [false, false, true]);
    assert_eq!(allowed(Rights::Unusable), [false, false, false]);
}

#[test]
fn exceptions_have_the_architectural_vectors() {
    let all = [
        Exception::Divide(crate::alu::DivideError::ByZero),
        Exception::Bound,
        Exception::InvalidOpcode,
        Exception::NotPresent(0),
        Exception::Stack(0),
        Exception::Protection(0),
        Exception::Float(crate::fpu::FloatPending::from_bits(1)),
        Exception::Simd(crate::f80::Exceptions::INVALID),
    ];
    assert_eq!(all.map(Exception::vector), [0, 5, 6, 11, 12, 13, 16, 19]);
}
