use super::*;

#[test]
fn widths_cut_and_extend() {
    for (width, bits, mask, sign, minus) in [
        (Width::W8, 8, 0xFF, 0x80, 0xFFFF_FFFF_FFFF_FF80),
        (Width::W16, 16, 0xFFFF, 0x8000, 0xFFFF_FFFF_FFFF_8000),
        (Width::W32, 32, 0xFFFF_FFFF, 0x8000_0000, 0xFFFF_FFFF_8000_0000),
        (Width::W64, 64, u64::MAX, 1 << 63, 1 << 63),
    ] {
        assert_eq!((width.bits(), u32::from(width.bytes()) * 8, width.mask(), width.sign()), (bits, bits, mask, sign));
        assert_eq!(width.sign_extend(sign), minus);
        assert_eq!(width.sign_extend(sign - 1), sign - 1);
        assert_eq!(width.sign_extend(u64::MAX), u64::MAX);
    }
}

#[test]
fn registers_follow_their_encoding() {
    let mut cpu = Cpu::new(0x40_0000);
    assert_eq!((cpu.rip, cpu.fs_base, cpu.gs_base, cpu.flags), (0x40_0000, 0, 0, Flags::INITIAL));
    for (bits, reg) in (0u8..).zip(Reg::ALL) {
        assert_eq!(Reg::from_bits(bits), reg);
        assert_eq!(Reg::from_bits(bits + 16), reg);
        assert_eq!((cpu.reg(reg), reg.number()), (0, bits));
        assert_eq!((reg.low(), XmmReg::from_bits(bits).low()), (bits % 8, bits % 8));
        cpu.set_reg(reg, 0x0102_0304_0506_0700 + u64::from(bits));
    }
    for (value, reg) in (0x0102_0304_0506_0700..).zip(Reg::ALL) {
        assert_eq!(cpu.reg(reg), value);
    }
    for bits in 0u8..16 {
        assert_eq!(XmmReg::from_bits(bits + 16), XmmReg::from_bits(bits));
        assert_eq!(cpu.xmm(XmmReg::from_bits(bits)), 0);
        assert_eq!((XmmReg::ALL[usize::from(bits)], XmmReg::from_bits(bits).number()), (XmmReg::from_bits(bits), bits));
        cpu.set_xmm(XmmReg::from_bits(bits), u128::from(bits) << 100 | 7);
    }
    for bits in 0u8..16 {
        assert_eq!(cpu.xmm(XmmReg::from_bits(bits)), u128::from(bits) << 100 | 7);
    }
    assert_eq!(cpu.mxcsr, Mxcsr::INIT);
}

#[test]
fn high_bytes_need_no_rex() {
    for (bits, high, owner) in [(4, ByteHigh::Ah, Reg::Rax), (5, ByteHigh::Ch, Reg::Rcx), (6, ByteHigh::Dh, Reg::Rdx), (7, ByteHigh::Bh, Reg::Rbx)] {
        assert_eq!(high.owner(), owner);
        assert_eq!(RegRef::from_bits(Width::W8, bits, false), RegRef::High(high));
        assert_eq!(RegRef::from_bits(Width::W8, bits, true), RegRef::Low(Reg::from_bits(bits)));
        assert_eq!(RegRef::from_bits(Width::W16, bits, false), RegRef::Low(Reg::from_bits(bits)));
    }
}

#[test]
fn writes_keep_or_clear_the_upper_bits() {
    const OLD: u64 = 0x1122_3344_5566_7788;
    for (width, reg, part, new) in [
        (Width::W8, RegRef::Low(Reg::Rax), 0x88, 0x1122_3344_5566_77FE),
        (Width::W8, RegRef::High(ByteHigh::Ah), 0x77, 0x1122_3344_5566_FE88),
        (Width::W16, RegRef::Low(Reg::Rax), 0x7788, 0x1122_3344_5566_BCFE),
        (Width::W32, RegRef::Low(Reg::Rax), 0x5566_7788, 0x5678_BCFE),
        (Width::W64, RegRef::Low(Reg::Rax), OLD, 0xAAAA_1234_5678_BCFE),
    ] {
        let mut cpu = Cpu::new(0);
        cpu.set_reg(Reg::Rax, OLD);
        assert_eq!(cpu.part(width, reg), part);
        cpu.set_part(width, reg, 0xAAAA_1234_5678_BCFE);
        assert_eq!(cpu.reg(Reg::Rax), new, "{width:?} {reg:?}");
    }
}

#[test]
fn canonical_addresses_end_at_bit_47() {
    for (value, want) in [
        (0, true),
        (0x7FFF_FFFF_FFFF, true),
        (0x8000_0000_0000, false),
        (0xFFFF_7FFF_FFFF_FFFF, false),
        (0xFFFF_8000_0000_0000, true),
        (u64::MAX, true),
    ] {
        assert_eq!(canonical(value), want, "{value:#x}");
    }
}
