//! 演算と状態の性質: どの幅の答えも、広い整数で計算したものと同じになる。実行器は、読んで解読した命令を一つずつ動かしたのと同じに動く。

#[cfg(test)]
mod properties {
    use proptest::prelude::*;
    use sake_cpu::Flags;
    use sake_harness::Flat;
    use sake_isa::{Access, Addr64, Cause, Gate, MemFault};
    use sake_x64::alu::{self, Dividend, DivideError, Update};
    use sake_isa::Operands;
    use sake_x64::decode::{DecodeError, decode};
    use sake_x64::exec::{Exit, completed, cpuid, fetch_decode, run, step, step_inst};
    use sake_x64::exec::cpuid::Subleaf;
    use sake_x64::inst::{AddrSize, Trap};
    use sake_x64::{Bank, ByteHigh, Cpu, Reg, RegRef, Width, canonical};

    const BASE: u64 = 0x7_0000_1000;
    const LEN: u64 = 0x400;

    fn width() -> impl Strategy<Value = Width> {
        prop_oneof![Just(Width::W8), Just(Width::W16), Just(Width::W32), Just(Width::W64)]
    }

    /// 幅の端と符号の境の近くが多い値。
    fn value() -> impl Strategy<Value = u64> {
        let edge = prop_oneof![Just(0u64), Just(0x80), Just(0x8000), Just(0x8000_0000), Just(1 << 63)];
        prop_oneof![
            (edge, 0u64..3, any::<bool>()).prop_map(|(edge, by, up)| if up { edge.wrapping_add(by) } else { edge.wrapping_sub(by) }),
            any::<u64>(),
            (any::<u64>(), 0u32..64).prop_map(|(value, by)| value >> by),
        ]
    }

    fn unsigned(width: Width, value: u64) -> u128 {
        u128::from(value) & (u128::MAX >> 128u32.strict_sub(width.bits()))
    }

    fn signed(width: Width, value: u64) -> i128 {
        let unused = 64u32.strict_sub(width.bits());
        i128::from(value.wrapping_shl(unused).cast_signed().wrapping_shr(unused))
    }

    /// 二つの幅の値へ分ける。
    fn halves(width: Width, whole: u128) -> (u64, u64) {
        let mask = u128::MAX >> 128u32.strict_sub(width.bits());
        (u64::try_from(whole & mask).unwrap(), u64::try_from(whole.wrapping_shr(width.bits()) & mask).unwrap())
    }

    /// 定義されたフラグ `defined` が `set` と同じか。
    fn says(update: Update, defined: u32, set: u32) -> bool {
        update.undefined() & defined == 0 && update.mask() & defined == defined && update.value() & defined == set & defined
    }

    fn code() -> impl Strategy<Value = Vec<u8>> {
        // xor・inc・lea・push・pop・jnz・nop・syscall・hlt と、読めない列。
        let piece = prop_oneof![
            4 => (0xC0u8..=0xFF).prop_map(|modrm| vec![0x48, 0x31, modrm]),
            4 => (0xC0u8..0xC8).prop_map(|modrm| vec![0x48, 0xFF, modrm]),
            2 => any::<u8>().prop_map(|by| vec![0x48, 0x8D, 0x41, by]),
            4 => (0x50u8..0x60).prop_map(|opcode| vec![opcode]),
            2 => any::<i8>().prop_map(|by| vec![0x75, by.cast_unsigned()]),
            2 => Just(vec![0x90]),
            1 => prop_oneof![Just(vec![0x0F, 0x05]), Just(vec![0xF4]), Just(vec![0xCC])],
            1 => prop::collection::vec(any::<u8>(), 1..5),
        ];
        prop::collection::vec(piece, 1..40).prop_map(|pieces| pieces.concat())
    }

    fn world(code: &[u8]) -> (Cpu, Flat) {
        let mut bytes = vec![0x90; usize::try_from(LEN).unwrap()];
        bytes[..code.len()].copy_from_slice(code);
        let mut cpu = Cpu::new(BASE);
        cpu.set_reg(Reg::Rsp, BASE.strict_add(0x300));
        (cpu, Flat { base: BASE, read_only: BASE.strict_add(LEN), bytes })
    }

    proptest! {
        #[test]
        fn products_match_wide_integers(width in width(), a in value(), b in value()) {
            let (pair, update) = alu::mul(width, Operands { a, b });
            let product = unsigned(width, a).wrapping_mul(unsigned(width, b));
            prop_assert_eq!((pair.low, pair.high), halves(width, product));
            let over = Flags::CF | Flags::OF;
            let wide = if pair.high == 0 { 0 } else { over };
            prop_assert!(says(update, over, wide));

            let (pair, update) = alu::imul(width, Operands { a, b });
            let product = signed(width, a).wrapping_mul(signed(width, b));
            prop_assert_eq!((pair.low, pair.high), halves(width, product.cast_unsigned()));
            let wide = if signed(width, pair.low) == product { 0 } else { over };
            prop_assert!(says(update, over, wide));
        }

        /// 商と余りは割られる数へ戻り、余りは割る数より小さく割られる数と同じ符号。幅に収まらない商は拒む。
        #[test]
        fn quotients_come_back(width in width(), low in value(), high in prop_oneof![Just(0u64), Just(u64::MAX), value()], divisor in value(), near in any::<bool>()) {
            // 商が収まることの多い組も作る。
            let high = if near { high & width.mask() & unsigned(width, divisor).to_le_bytes().map(u64::from)[0] >> 1 } else { high };
            let dividend = Dividend { low, high, divisor };
            let whole = unsigned(width, high).wrapping_shl(width.bits()) | unsigned(width, low);
            let by = unsigned(width, divisor);
            match alu::div(width, dividend) {
                Ok((pair, update)) => {
                    let (quotient, rest) = (u128::from(pair.low), u128::from(pair.high));
                    prop_assert!(rest < by && pair.low <= width.mask());
                    prop_assert_eq!(quotient.wrapping_mul(by).wrapping_add(rest), whole);
                    prop_assert_eq!(update.undefined(), Flags::STATUS);
                }
                Err(DivideError::ByZero) => prop_assert_eq!(by, 0),
                Err(DivideError::Overflow) => prop_assert!(by != 0 && unsigned(width, high) >= by),
            }

            let unused = 128u32.strict_sub(width.bits().strict_mul(2));
            let whole = whole.wrapping_shl(unused).cast_signed().wrapping_shr(unused);
            let by = signed(width, divisor);
            let limit = i128::from(width.sign());
            match alu::idiv(width, dividend) {
                Ok((pair, update)) => {
                    let (quotient, rest) = (signed(width, pair.low), signed(width, pair.high));
                    prop_assert!(pair.low <= width.mask() && pair.high <= width.mask());
                    prop_assert!(rest.unsigned_abs() < by.unsigned_abs() && (rest == 0 || (rest < 0) == (whole < 0)));
                    prop_assert_eq!(quotient.wrapping_mul(by).wrapping_add(rest), whole);
                    prop_assert_eq!(update.undefined(), Flags::STATUS);
                }
                Err(DivideError::ByZero) => prop_assert_eq!(by, 0),
                Err(DivideError::Overflow) => {
                    prop_assert!(by != 0);
                    let quotient = whole.checked_div(by);
                    prop_assert!(quotient.is_none_or(|quotient| quotient >= limit || quotient < limit.wrapping_neg()));
                }
            }
        }

        /// 論理演算と 1 を数える演算と 1 を探す演算は、ビットを一つずつ見た答えと同じ。
        #[test]
        fn bits_are_counted_one_by_one(width in width(), a in value()) {
            let held: Vec<u64> = (0..u64::from(width.bits())).filter(|at| a >> at & 1 == 1).collect();
            let zero = if held.is_empty() { Flags::ZF } else { 0 };
            let (count, update) = alu::population(width, a);
            prop_assert_eq!(count, u64::try_from(held.len()).unwrap());
            prop_assert!(says(update, Flags::STATUS, zero));
            for (reverse, wanted) in [(false, held.first()), (true, held.last())] {
                let (found, update) = alu::bit_scan(reverse, width, a);
                prop_assert_eq!(found, wanted.copied());
                prop_assert!(says(update, Flags::ZF, zero));
                prop_assert_eq!(update.undefined(), Flags::STATUS & !Flags::ZF);
            }
            let (result, update) = alu::logic(width, a & width.mask());
            prop_assert_eq!(result, a & width.mask());
            let sign = if held.last() == Some(&u64::from(width.bits()).strict_sub(1)) { Flags::SF } else { 0 };
            let even = if held.iter().filter(|at| **at < 8).count().is_multiple_of(2) { Flags::PF } else { 0 };
            prop_assert!(says(update, Flags::STATUS & !Flags::AF, zero | sign | even));
        }

        /// 符号の拡張と正準の番地は、上のビットが符号のビットと同じことだけで決まる。
        #[test]
        fn signs_fill_the_high_bits(width in width(), value in prop_oneof![value(), any::<u64>().prop_map(|value| (value.cast_signed() >> 17).cast_unsigned())], flip in prop::option::of(47u32..64)) {
            prop_assert_eq!(width.sign(), (width.mask() >> 1).strict_add(1));
            prop_assert_eq!(i128::from(width.sign_extend(value).cast_signed()), signed(width, value));
            let address = flip.map_or(value, |at| value ^ 1 << at);
            let high = address >> 47;
            prop_assert_eq!(canonical(address), high == 0 || high == 0x1_FFFF);
        }

        /// レジスタの一部を書くと、8・16 ビットは残りを保ち、32 ビットは上を 0 にする。他のレジスタは変わらない。
        #[test]
        fn parts_write_only_their_bytes(values: [u64; 16], number in 0u8..16, high in prop::option::of(0usize..4), width in width(), value: u64) {
            let mut cpu = Cpu::new(0);
            let mut bank = Bank::new([0; 16]);
            for (reg, value) in Reg::ALL.into_iter().zip(values) {
                cpu.set_reg(reg, value);
                bank.set(reg, value);
            }
            prop_assert_eq!(bank.values(), values);
            let (part, owner, from, bytes) = if let Some(high) = high {
                let part = [ByteHigh::Ah, ByteHigh::Ch, ByteHigh::Dh, ByteHigh::Bh][high];
                prop_assert_eq!(part.owner(), Reg::ALL[high]);
                (RegRef::High(part), high, 1usize, 1)
            } else {
                (RegRef::Low(Reg::from_bits(number)), usize::from(number), 0, usize::from(width.bytes()))
            };
            let width = if high.is_some() { Width::W8 } else { width };
            let mut wanted = values;
            let mut held = values[owner].to_le_bytes();
            let mut read = [0; 8];
            read[..bytes].copy_from_slice(&held[from..from.strict_add(bytes)]);
            prop_assert_eq!(cpu.part(width, part), u64::from_le_bytes(read));
            held[from..from.strict_add(bytes)].copy_from_slice(&value.to_le_bytes()[..bytes]);
            if bytes == 4 {
                held[4..].fill(0);
            }
            wanted[owner] = u64::from_le_bytes(held);
            cpu.set_part(width, part, value);
            prop_assert_eq!(Reg::ALL.map(|reg| cpu.reg(reg)), wanted);
        }

        /// 番地の幅 (接頭辞 67) は、`lea` の結果をその幅で切る。
        #[test]
        fn an_address_wraps_at_its_width(rcx: u64, rdx: u64, by: i8, narrow: bool) {
            let lea = [0x48, 0x8D, 0x44, 0x11, by.cast_unsigned()];
            let code: Vec<u8> = narrow.then_some(0x67).into_iter().chain(lea).collect();
            let (mut cpu, mut ram) = world(&code);
            cpu.set_reg(Reg::Rcx, rcx);
            cpu.set_reg(Reg::Rdx, rdx);
            prop_assert!(step(&mut cpu, &mut ram).is_ok());
            let (size, bytes) = if narrow { (AddrSize::A32, 4) } else { (AddrSize::A64, 8) };
            prop_assert_eq!(size.width().bytes(), bytes);
            let mut sum = rcx.wrapping_add(rdx).wrapping_add_signed(i64::from(by)).to_le_bytes();
            sum[usize::from(bytes)..].fill(0);
            prop_assert_eq!(cpu.reg(Reg::Rax), u64::from_le_bytes(sum));
        }

        /// CPUID の知らない番号は、基本の最大の番号 (7) の表を返す。
        #[test]
        fn an_unknown_leaf_is_the_last_basic_one(eax in prop_oneof![0u32..0x40, 0x7FFF_FFF0u32..0x8000_0020, any::<u32>()], ecx in prop_oneof![0u32..4, any::<u32>()]) {
            let [most, ..] = cpuid::leaf(0, Subleaf(0));
            let [extended, ..] = cpuid::leaf(0x8000_0000, Subleaf(0));
            let known = eax <= most || (0x8000_0000..=extended).contains(&eax);
            prop_assert!(known || cpuid::leaf(eax, Subleaf(ecx)) == cpuid::leaf(most, Subleaf(ecx)));
        }

        /// 命令は、メモリの終わりまでに収まれば読めて、収まらなければ終わりの番地の実行の失敗になる。
        #[test]
        fn fetching_stops_where_memory_ends(code in prop::collection::vec(any::<u8>(), 1..20), left in 1u64..20) {
            let (_, mut ram) = world(&[]);
            let rip = BASE.strict_add(LEN).strict_sub(left);
            let at = ram.offset(rip).unwrap();
            for (byte, value) in ram.bytes[at..].iter_mut().zip(&code) {
                *byte = *value;
            }
            let held: Vec<u8> = ram.bytes[at..].iter().copied().take(15).collect();
            let end = Exit::Fault(MemFault { addr: Addr64::new(BASE.strict_add(LEN)), access: Access::Execute, cause: Cause::NotPresent });
            match (decode(&held, rip), fetch_decode(&mut ram, rip)) {
                (Ok(inst), found) => prop_assert_eq!(found, Ok(inst)),
                (Err(DecodeError::Short), found) => prop_assert_eq!(found, Err(end)),
                (Err(DecodeError::Unsupported), Err(Exit::Unsupported(why))) => prop_assert_eq!((why.rip, &why.bytes[..usize::from(why.len)]), (rip, held.as_slice())),
                (Err(DecodeError::Invalid), found) => prop_assert_eq!(found, Err(Exit::Trap(Trap::InvalidOpcode))),
                (Err(DecodeError::TooLong), found) => prop_assert_eq!(found, Err(Exit::Trap(Trap::TooLong))),
                (Err(DecodeError::Unsupported), found) => prop_assert!(false, "{:?}", found),
            }
        }

        /// まとめて実行した結果は、一命令ずつ実行したのと同じ (実行量・境界・止まる命令のどれで終わっても)。
        #[test]
        fn a_run_is_its_steps(code in code(), budget in 0u64..60, gate in prop::option::of((0u64..120, 0u64..8)), trap in prop::bool::weighted(0.1)) {
            let (mut cpu, mut ram) = world(&code);
            cpu.flags = Flags::from_bits(if trap { Flags::TF } else { 0 });
            let (mut one, mut other) = (cpu, ram.clone());
            let gate = gate.map(|(from, len)| Gate { first: Addr64::new(BASE.strict_add(from)), last: Addr64::new(BASE.strict_add(from).strict_add(len)) });
            let (mut steps, mut exit) = (0u64, None);
            while exit.is_none() {
                let at = Addr64::new(one.rip);
                exit = if gate.is_some_and(|gate| gate.first <= at && at <= gate.last) {
                    Some(Exit::Gate(at))
                } else if steps == budget {
                    Some(Exit::Budget)
                } else {
                    let stopped = fetch_decode(&mut other, one.rip).and_then(|inst| {
                        let before = one;
                        let done = step_inst(&mut one, &mut other, inst);
                        if let Err(exit) = done && completed(exit) == 0 {
                            assert_eq!(one, before, "止まった命令が状態を変えた");
                        }
                        done
                    }).err();
                    steps = steps.strict_add(stopped.map_or(1, completed));
                    stopped
                };
            }
            let ran = run(&mut cpu, &mut ram, gate, budget);
            prop_assert_eq!((Some(ran.exit), ran.steps), (exit, steps));
            prop_assert_eq!(cpu, one);
            prop_assert!(ram.bytes == other.bytes, "メモリが違う");
        }
    }
}
