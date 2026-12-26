//! CONTEXT の像と、例外の配送の置き場所の性質。

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_cpu::Flags;
    use sake_cpu::sse::Mxcsr;
    use sake_win64::context::{CONTEXT, CONTEXT_CONTROL, CONTEXT_FLOATING_POINT, CONTEXT_INTEGER, FLAGS_AT, Frame, INTERRUPTS, Interrupted, RECORD, USER_FLAGS, PARAMETERS, Record, capture, decode, encode, load_registers, machine_frame, store_registers};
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

    /// CONTEXT の大きさ。
    const CONTEXT_BYTES: u64 = 0x4D0;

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
        fn the_unwound_registers_round_trip(saved in cpus(), before in cpus(), bytes in any::<[u8; 32]>()) {
            // 欄を埋めておく値を、CONTEXT の長さだけ繰り返す。
            let filled: Vec<u8> = bytes.iter().copied().cycle().take(CONTEXT).collect();
            let mut out = filled.clone();
            store_registers(&mut out, &saved);
            let mut cpu = before;
            load_registers(&mut cpu, &out);
            for reg in Reg::ALL {
                prop_assert_eq!(cpu.reg(reg), saved.reg(reg));
            }
            for reg in XmmReg::ALL {
                prop_assert_eq!(cpu.xmm(reg), saved.xmm(reg));
            }
            prop_assert_eq!((cpu.rip, cpu.flags, cpu.mxcsr), (saved.rip, before.flags, before.mxcsr));
            // 読んだレジスタを書き戻すと、像は元のまま。
            let mut again = filled.clone();
            load_registers(&mut cpu, &filled);
            store_registers(&mut again, &cpu);
            prop_assert_eq!(again, filled);
        }

        #[test]
        fn a_capture_keeps_the_other_fields(saved in cpus(), byte: u8) {
            let mut out = [byte; CONTEXT];
            capture(&mut out, &saved);
            let whole = encode(&saved);
            // ContextFlags と、引数の置き場・デバッグレジスタ・ベクタレジスタの他は、配送の CONTEXT と同じ。
            for (at, (&captured, &encoded)) in out.iter().zip(&whole).enumerate() {
                let untouched = at < FLAGS_AT || (0x48..0x78).contains(&at) || at >= 0x300;
                if untouched {
                    prop_assert_eq!(captured, byte, "{:#x}", at);
                } else if !(FLAGS_AT..FLAGS_AT + 4).contains(&at) {
                    prop_assert_eq!(captured, encoded, "{:#x}", at);
                }
            }
            prop_assert_eq!(out.get(FLAGS_AT..FLAGS_AT + 4), Some(&0x0010_000F_u32.to_le_bytes()[..]));
        }

        #[test]
        fn a_record_round_trips(code: u32, flags: u32, address: u64, count in 0u32..16, information in any::<[u64; PARAMETERS]>()) {
            let record = Record { code, flags, address, count, information };
            prop_assert_eq!(Record::read(&record.bytes()), record);
            prop_assert_eq!(usize::try_from(RECORD), Ok(record.bytes().len()));
        }

        #[test]
        fn the_machine_frame_lies_below(below in 0x1000_u64.., rip: u64, flags: u32, rsp: u64) {
            let (top, frame) = machine_frame(below, Interrupted { rip, flags, rsp });
            prop_assert_eq!(top & 15, 0);
            prop_assert!(top.checked_add(72).is_some_and(|end| end <= below));
            prop_assert!(below.wrapping_sub(top) < 72 + 16);
            let words: Vec<u64> = frame.as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word)).collect();
            prop_assert_eq!(words, vec![rip, 0x33, u64::from(flags), rsp, 0x2B]);
        }

        #[test]
        fn any_bytes_leave_only_allowed_flags(bytes in proptest::collection::vec(any::<u8>(), 0..0x4E0), before in cpus()) {
            let mut cpu = before;
            decode(&mut cpu, &bytes);
            prop_assert_eq!(cpu.flags.bits() & !(USER_FLAGS | INTERRUPTS | before.flags.bits()), 0);
        }

        #[test]
        fn the_frame_lies_below_the_stack_pointer(rsp in 0x1_0000_u64..) {
            let frame = Frame::below(rsp);
            prop_assert_eq!((frame.context & 15, frame.record & 15, frame.pointers & 15), (0, 0, 0));
            prop_assert_eq!(usize::try_from(CONTEXT_BYTES), Ok(CONTEXT));
            let ends_below = |start: u64, len: u64, top: u64| start.checked_add(len).is_some_and(|end| end <= top);
            prop_assert!(ends_below(frame.context, CONTEXT_BYTES, rsp));
            prop_assert!(ends_below(frame.record, RECORD, frame.context));
            prop_assert!(ends_below(frame.pointers, 16, frame.record));
            // 置くものの大きさと、二度の 16 への切り下げより深くは使わない。
            prop_assert!(ends_below(rsp.wrapping_sub(CONTEXT_BYTES).wrapping_sub(RECORD), 0, frame.pointers.wrapping_add(16 + 16 + 16)));
            let contents = frame.contents();
            let (record, context) = contents.split_at(8);
            prop_assert_eq!(record, frame.record.to_le_bytes());
            prop_assert_eq!(context, frame.context.to_le_bytes());
        }
    }
}
