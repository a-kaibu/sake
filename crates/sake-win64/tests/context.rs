//! CONTEXT の像と、例外の配送の置き場所の性質。

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_cpu::Flags;
    use sake_cpu::sse::Mxcsr;
    use sake_win64::context::{CONTEXT, CONTEXT_CONTROL, CONTEXT_FLOATING_POINT, CONTEXT_INTEGER, FLAGS_AT, Frame, INTERRUPTS, RECORD, USER_FLAGS, decode, encode};
    use sake_x64::{Cpu, Reg, XmmReg};

    /// 汎用レジスタ・RIP・RFLAGS (ゲストが書けるビット)・XMM・MXCSR を持つ状態。
    fn cpus() -> impl Strategy<Value = Cpu> {
        (any::<[u64; 16]>(), any::<u64>(), any::<u32>(), any::<[u128; 16]>(), any::<u16>()).prop_map(|(regs, rip, flags, xmm, mxcsr)| {
            let mut cpu = Cpu::new(rip);
            for (reg, value) in Reg::ALL.into_iter().zip(regs) {
                cpu.set_reg(reg, value);
            }
            for (reg, value) in XmmReg::ALL.into_iter().zip(xmm) {
                cpu.set_xmm(reg, value);
            }
            cpu.flags = Flags::from_bits(flags & USER_FLAGS | INTERRUPTS);
            cpu.mxcsr = Mxcsr::from_bits(mxcsr);
            cpu
        })
    }

    /// `bytes` の ContextFlags を `flags` にする。
    fn flagged(mut bytes: [u8; CONTEXT], flags: u32) -> [u8; CONTEXT] {
        for (slot, byte) in bytes.iter_mut().skip(FLAGS_AT).zip(flags.to_le_bytes()) {
            *slot = byte;
        }
        bytes
    }

    proptest! {
        #[test]
        fn a_context_gives_back_the_state(saved in cpus(), before in cpus()) {
            let mut cpu = before;
            decode(&mut cpu, &encode(&saved));
            for reg in Reg::ALL {
                prop_assert_eq!(cpu.reg(reg), saved.reg(reg));
            }
            for reg in XmmReg::ALL {
                prop_assert_eq!(cpu.xmm(reg), saved.xmm(reg));
            }
            prop_assert_eq!((cpu.rip, cpu.flags, cpu.mxcsr), (saved.rip, saved.flags, saved.mxcsr));
        }

        #[test]
        fn only_the_flagged_parts_are_read(saved in cpus(), before in cpus(), control: bool, integer: bool, float: bool) {
            // CONTEXT_AMD64 のビットは常に立ち、部分ごとのビットだけを選ぶ。
            let pick = |on: bool, flag: u32| if on { flag } else { 0x0010_0000 };
            let flags = pick(control, CONTEXT_CONTROL) | pick(integer, CONTEXT_INTEGER) | pick(float, CONTEXT_FLOATING_POINT);
            let mut cpu = before;
            decode(&mut cpu, &flagged(encode(&saved), flags));
            let from = |on: bool| if on { saved } else { before };
            for reg in Reg::ALL {
                let part = if reg == Reg::Rsp { control } else { integer };
                prop_assert_eq!(cpu.reg(reg), from(part).reg(reg));
            }
            for reg in XmmReg::ALL {
                prop_assert_eq!(cpu.xmm(reg), from(float).xmm(reg));
            }
            prop_assert_eq!((cpu.rip, cpu.flags, cpu.mxcsr), (from(control).rip, from(control).flags, from(float).mxcsr));
        }

        #[test]
        fn any_bytes_leave_only_allowed_flags(bytes in proptest::collection::vec(any::<u8>(), 0..CONTEXT + 16), before in cpus()) {
            let mut cpu = before;
            decode(&mut cpu, &bytes);
            prop_assert_eq!(cpu.flags.bits() & !(USER_FLAGS | INTERRUPTS | before.flags.bits()), 0);
        }

        #[test]
        fn the_frame_lies_below_the_stack_pointer(rsp in 0x1_0000_u64..) {
            let frame = Frame::below(rsp);
            prop_assert_eq!((frame.context % 16, frame.record % 16, frame.pointers % 16), (0, 0, 0));
            prop_assert!(frame.context + CONTEXT as u64 <= rsp);
            prop_assert!(frame.record + RECORD <= frame.context);
            prop_assert!(frame.pointers + 16 <= frame.record);
            prop_assert!(rsp - frame.pointers < CONTEXT as u64 + RECORD + 64);
            let contents = frame.contents();
            prop_assert_eq!(&contents[..8], &frame.record.to_le_bytes()[..]);
            prop_assert_eq!(&contents[8..], &frame.context.to_le_bytes()[..]);
        }
    }
}
