use proptest::prelude::*;

use super::*;

/// 浮動小数点のレジスタの値。
fn math() -> impl Strategy<Value = Math> {
    (any::<u32>(), any::<u32>(), any::<[u128; 32]>()).prop_map(|(status, control, vectors)| Math { status, control, vectors })
}

/// 記録の列を 4096 バイトの領域に置く。
fn area(records: &[u8]) -> Vec<u8> {
    let mut out = records.to_vec();
    out.resize(RECORDS_LEN, 0);
    out
}

/// 番号と長さと中身の記録。
fn record(magic: u32, size: u32, body: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = magic.to_le_bytes().into_iter().chain(size.to_le_bytes()).chain(body.iter().copied()).collect();
    out.resize(usize::try_from(size).unwrap().max(8), 0);
    out
}

proptest! {
    #[test]
    fn a_frame_sits_below_the_stack_it_is_given(pointer in 0x10_0000_u64..0xffff_0000_0000, alternate: bool, start in 0x10_0000_u64..0xffff_0000_0000, size in prop_oneof![Just(0_u64), 2048_u64..65536], inside: bool) {
        let stack = AltStack { start, flags: 0, size };
        let pointer = if inside && size != 0 { start.wrapping_add(size) } else { pointer };
        let placed = place(pointer, alternate, stack);
        let top = if alternate && size != 0 && !stack.holds(pointer) { start.wrapping_add(size) } else { pointer };
        prop_assert_eq!(placed.frame % 16, 0);
        prop_assert_eq!(placed.record % 16, 0);
        prop_assert_eq!(placed.record.wrapping_sub(placed.frame), FRAME);
        prop_assert!(placed.record.wrapping_add(16) <= top);
        prop_assert!(placed.record.wrapping_add(32) > top);
    }

    #[test]
    fn a_context_reads_back(fault_address: u64, registers: [u64; GENERAL], sp: u64, pc: u64, pstate: u64, stack: [u8; 24], blocked: u64) {
        let context = Context { fault_address, registers, sp, pc, pstate };
        let bytes = context.bytes();
        prop_assert_eq!(bytes.first_chunk::<MACHINE_LEN>().map(Context::read), Some(context));
        prop_assert_eq!(bytes.len(), MACHINE_LEN);
        let head = Head { stack, blocked };
        let bytes = head.bytes();
        prop_assert_eq!(bytes.first_chunk::<HEAD_LEN>().map(Head::read), Some(head));
        prop_assert_eq!(bytes.len(), HEAD_LEN);
    }

    #[test]
    fn only_user_mode_states_are_restored(pstate: u64, bit in prop_oneof![0_u32..5, 6_u32..10]) {
        let context = |pstate| Context { fault_address: 0, registers: [0; GENERAL], sp: 0, pc: 0, pstate };
        prop_assert!(context(pstate & !0x3DF).returnable());
        prop_assert!(!context(pstate | 1 << bit).returnable());
    }

    #[test]
    fn records_read_back(math in math(), syndrome: Option<u64>) {
        let written = Records { math, syndrome }.bytes();
        prop_assert_eq!(written.len(), syndrome.map_or(536, |_| 552));
        prop_assert_eq!(parse(&area(&written), Some(0x1000), None), Some(Parsed::Done(math)));
    }

    #[test]
    fn broken_records_are_refused(math in math(), at in 0_usize..8, value: u8) {
        let good = Records { math, syndrome: Some(1) }.bytes();
        let fpsimd = &good[..528];
        let end = record(0, 0, &[]);
        let unknown = record(0x5356_4501, 16, &[]);
        let cases = [
            end.clone(),
            [fpsimd, fpsimd, &end].concat(),
            [fpsimd, &unknown, &end].concat(),
            [fpsimd, &record(0, 8, &[])].concat(),
            [fpsimd, &record(0x4553_5201, 4, &[]), &end].concat(),
            [fpsimd, &record(0x4553_5201, 4000, &[])].concat(),
        ];
        for broken in cases {
            prop_assert_eq!(parse(&area(&broken), Some(0x1000), None), None);
        }
        // (終わりの記録より前で切れた列)
        prop_assert_eq!(parse(fpsimd, Some(0x1000), None), None);
        let mut damaged = good.clone();
        damaged[at] = value;
        if damaged != good {
            prop_assert_eq!(parse(&area(&damaged), Some(0x1000), None), None);
        }
    }

    #[test]
    fn records_continue_outside_the_frame(math in math(), base in (1_u64..0x1000).prop_map(|page| page.wrapping_mul(16)), len in (1_u64..64).prop_map(|count| count.wrapping_mul(16)), wrong in 1_u64..64) {
        let extra = |data: u64, len: u64| {
            let body: Vec<u8> = data.to_le_bytes().into_iter().chain(u32::try_from(len).unwrap().to_le_bytes()).collect();
            [record(0x4558_5401, 32, &body), record(0, 0, &[])].concat()
        };
        let next = base.wrapping_add(48);
        let outside = Records { math, syndrome: None }.bytes();
        let parsed = parse(&area(&extra(next, len)), Some(base), None);
        prop_assert_eq!(parsed, Some(Parsed::Extended { at: next, len: usize::try_from(len).unwrap(), math: None }));
        prop_assert_eq!(parse(&area(&outside), None, None), Some(Parsed::Done(math)));
        prop_assert_eq!(parse(&area(&extra(next.wrapping_add(wrong), len)), Some(base), None), None);
        prop_assert_eq!(parse(&area(&extra(next, len.wrapping_add(8))), Some(base), None), None);
        prop_assert_eq!(parse(&area(&extra(next, EXTRA_MOST.wrapping_add(16))), Some(base), None), None);
        prop_assert_eq!(parse(&area(&extra(next, len)), None, None), None);
    }

    #[test]
    fn a_page_fault_names_its_level(address in 0_u64..1 << 48, high in 1_u64 << 48..) {
        for (level, status) in [(Level::Refused, 0x0F), (Level::Zero, 4), (Level::One, 5), (Level::Two, 6), (Level::Three, 7)] {
            for (touch, base, kernel) in [(Touch::Read, 0x9200_0000, 0x9200_0004), (Touch::Write, 0x9200_0040, 0x9200_0004), (Touch::Fetch, 0x8200_0000, 0x8200_0004)] {
                prop_assert_eq!(page(address, level, touch), Fault { address, syndrome: Some(base | status) });
                prop_assert_eq!(page(high, level, touch), Fault { address: high, syndrome: Some(kernel) });
            }
        }
    }

    #[test]
    fn alignment_faults_match_linux(address: u64) {
        prop_assert_eq!(data_alignment(address, false), Fault { address, syndrome: Some(0x9200_0021) });
        prop_assert_eq!(data_alignment(address, true), Fault { address, syndrome: Some(0x9200_0061) });
        prop_assert_eq!(sp_alignment(), Fault { address: 0, syndrome: Some(0x9A00_0000) });
        prop_assert_eq!(pc_alignment(), Fault { address: 0, syndrome: Some(0x8A00_0000) });
    }
}
