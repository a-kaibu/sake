//! このモジュールの試験。

use super::*;

/// 符号の拡張と部分の読み出しは、全ての 8 ビットと代表の 16 ビットの値と、上位のどのビットでも、符号つき
/// の整数の変換・ビットのずらしと同じ。
#[test]
fn sign_extension_and_parts_match_integer_conversions() {
    for high in [0u32, 0x1234_5600, 0xFFFF_FF00] {
        for byte in 0..=u8::MAX {
            let value = high | u32::from(byte);
            assert_eq!(Width::W8.sign_extend(value), i32::from(i8::from_le_bytes([byte])).cast_unsigned(), "{value:#x}");
        }
    }
    for word in (0..=u16::MAX).step_by(97).chain([0x7FFF, 0x8000, 0xFFFF]) {
        for high in [0u32, 0xABCD_0000] {
            let value = high | u32::from(word);
            assert_eq!(Width::W16.sign_extend(value), i32::from(i16::from_le_bytes(word.to_le_bytes())).cast_unsigned(), "{value:#x}");
        }
    }
    let mut cpu = Cpu::new(0);
    for value in [0x1234_5678u32, 0xFFFF_FFFF, 0x8081_8283, 0, 0x00FF_00FF] {
        cpu.set_reg(Reg::Ecx, value);
        let part = |part| cpu.regs.part(RegRef { reg: Reg::Ecx, part });
        assert_eq!([part(Part::Low8), part(Part::High8), part(Part::Low16), part(Part::Full)], [value & 0xFF, (value >> 8) & 0xFF, value & 0xFFFF, value], "{value:#x}");
    }
}

#[test]
fn registers_parts_and_flags_read_back_what_was_written() {
    let widths = [Width::W8, Width::W16, Width::W32];
    assert_eq!(widths.map(Width::bits), [8, 16, 32]);
    assert_eq!(widths.map(Width::bytes), [1, 2, 4]);
    assert_eq!(widths.map(Width::mask), [0xFF, 0xFFFF, 0xFFFF_FFFF]);
    assert_eq!(widths.map(Width::sign), [0x80, 0x8000, 0x8000_0000]);
    // 符号の広げ方は幅ごとに、正 (最上位が 0)・負 (最上位が 1)・境界と上位のゴミを広げる。
    for (value, extended) in [
        (0x1234_5680, [0xFFFF_FF80, 0x5680, 0x1234_5680]),
        (0x7F, [0x7F, 0x7F, 0x7F]),
        (0x80, [0xFFFF_FF80, 0x80, 0x80]),
        (0xFF, [0xFFFF_FFFF, 0xFF, 0xFF]),
        (0x7FFF, [0xFFFF_FFFF, 0x7FFF, 0x7FFF]),
        (0x8000, [0, 0xFFFF_8000, 0x8000]),
        (0xFFFF, [0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFFF]),
        (0xABCD_0000, [0, 0, 0xABCD_0000]),
    ] {
        assert_eq!(widths.map(|width| width.sign_extend(value)), extended, "{value:#x}");
    }
    for (at, reg) in Reg::ALL.into_iter().enumerate() {
        assert_eq!(Reg::from_bits(u8::try_from(at).unwrap() | 8), reg);
        assert_eq!(usize::try_from(reg.number()).unwrap(), at);
    }
    assert_eq!(RegRef::from_bits(Width::W8, 4), RegRef::AH);
    assert_eq!(RegRef::from_bits(Width::W8, 1), RegRef::low(Width::W8, Reg::Ecx));
    assert_eq!(RegRef::from_bits(Width::W16, 2), RegRef::low(Width::W16, Reg::Edx));
    assert_eq!(RegRef::from_bits(Width::W32, 7), RegRef::full(Reg::Edi));
    assert_eq!(widths.map(RegRef::accumulator), [RegRef::low(Width::W8, Reg::Eax), RegRef::low(Width::W16, Reg::Eax), RegRef::full(Reg::Eax)]);
    assert_eq!(widths.map(RegRef::accumulator_high), [RegRef::AH, RegRef::low(Width::W16, Reg::Edx), RegRef::full(Reg::Edx)]);

    let mut cpu = Cpu::new(0x40_1000);
    assert_eq!((cpu.eip, cpu.flags, cpu.fpu, cpu.reg(Reg::Eax)), (0x40_1000, Flags::INITIAL, crate::fpu::Fpu::INIT, 0));
    assert_eq!(Regs::new(7), Regs { eip: 7, ..cpu.regs });
    for reg in Reg::ALL {
        cpu.set_reg(reg, 0x1122_3344 ^ reg.number());
    }
    for reg in Reg::ALL {
        assert_eq!(cpu.reg(reg), 0x1122_3344 ^ reg.number());
    }
    cpu.set_part(RegRef::AH, 0xAB);
    cpu.set_part(RegRef::low(Width::W8, Reg::Eax), 0xCD);
    assert_eq!((cpu.reg(Reg::Eax), cpu.part(RegRef::AH), cpu.part(RegRef::low(Width::W16, Reg::Eax))), (0x1122_ABCD, 0xAB, 0xABCD));
    // 部分の読み出しは上位を落とす。
    assert_eq!(cpu.part(RegRef::low(Width::W8, Reg::Eax)), 0xCD);
    cpu.set_reg(Reg::Ebx, 0x1234_5678);
    assert_eq!((cpu.part(RegRef::low(Width::W8, Reg::Ebx)), cpu.part(RegRef { reg: Reg::Ebx, part: Part::High8 }), cpu.part(RegRef::low(Width::W16, Reg::Ebx)), cpu.part(RegRef::full(Reg::Ebx))), (0x78, 0x56, 0x5678, 0x1234_5678));
    cpu.set_part(RegRef::low(Width::W16, Reg::Ecx), 0xFFFF_0001);
    assert_eq!(cpu.reg(Reg::Ecx), 0x1122_0001);
    cpu.set_part(RegRef::full(Reg::Edx), 5);
    assert_eq!((cpu.part(RegRef::full(Reg::Edx)), cpu.reg(Reg::Ebx)), (5, 0x1234_5678));

    let flags = Flags::from_bits(Flags::CF | (1 << 16) | Flags::IF);
    assert_eq!(flags.bits(), Flags::CF | (1 << 1) | (1 << 16) | Flags::IF);
    assert!(flags.any(Flags::CF | Flags::ZF) && !flags.any(Flags::ZF));
    assert_eq!(flags.with(Masked { mask: Flags::CF | Flags::ZF, value: Flags::ZF }).bits(), Flags::ZF | (1 << 1) | (1 << 16) | Flags::IF);
    assert_eq!(flags.pushed(), Flags::CF | (1 << 1) | Flags::IF);
    // POPFD は IF を変えない。
    assert_eq!(flags.popped(Flags::DF).bits(), Flags::DF | (1 << 1) | (1 << 16) | Flags::IF);
    assert_eq!(flags.word_popped(0xFFFF_0040), (1 << 16) | 0x0040);
}
