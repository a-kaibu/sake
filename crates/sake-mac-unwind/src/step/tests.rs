use macho_unwind_info::opcodes::{OpcodeX86_64, RegisterNameX86_64};
use proptest::prelude::*;

use super::*;

/// 別の読み方のレジスタの DWARF の番号。
const fn number(register: RegisterNameX86_64) -> usize {
    match register {
        RegisterNameX86_64::Rbx => RBX,
        RegisterNameX86_64::R12 => 12,
        RegisterNameX86_64::R13 => 13,
        RegisterNameX86_64::R14 => 14,
        RegisterNameX86_64::R15 => 15,
        RegisterNameX86_64::Rbp => RBP,
    }
}

/// 番地ごとに違う語。
fn memory(at: u64) -> u64 {
    at.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

fn registers() -> impl Strategy<Value = Registers> {
    (any::<[u64; 16]>(), any::<u64>()).prop_map(|(general, ip)| Registers { general, ip })
}

proptest! {
    #[test]
    fn permutations_are_orderings(count in 0u32..=6) {
        let total: u32 = (0..count).map(|at| 6u32.saturating_sub(at)).product();
        let mut seen: Vec<Vec<u32>> = Vec::new();
        for encoded in 0..total {
            let order = permutation(Order { count, encoded }).unwrap();
            prop_assert_eq!(order.len(), usize::try_from(count).unwrap());
            prop_assert!(order.iter().enumerate().all(|(at, register)| !order[..at].contains(register)));
            prop_assert!(order.iter().all(|register| (1..=6).contains(register)));
            prop_assert!(!seen.contains(&order));
            seen.push(order);
        }
        prop_assert_eq!(seen.len(), usize::try_from(total).unwrap());
    }

    #[test]
    fn frames_are_unwound_as_they_were_built(mode in 1u32..=3, bits in 0u32..0x0100_0000, before in registers(), start in 0u64..1 << 40) {
        let encoding = mode << 24 | bits;
        let done = stepped(Function { encoding, start }, &before, |at| Some(memory(at)));
        let mut expected = before;
        match OpcodeX86_64::parse(encoding) {
            OpcodeX86_64::FrameBased { stack_offset_in_bytes, saved_regs } => {
                let frame = before.get(RBP);
                let saved = frame.wrapping_sub(stack_offset_in_bytes.into());
                // (別の読み方は、高い番地のものから並べる)
                let slots = saved_regs.iter().rev().enumerate();
                for (slot, register) in slots.filter_map(|(slot, register)| register.as_ref().map(|register| (slot, register))) {
                    expected.set(number(*register), memory(saved.wrapping_add(u64::try_from(slot).unwrap().wrapping_mul(8))));
                }
                expected.set(RBP, memory(frame));
                expected.set(RSP, frame.wrapping_add(16));
                expected.ip = memory(frame.wrapping_add(8));
                // (7 は無いレジスタで、断る)
                if (0..5u32).any(|slot| (encoding >> slot.wrapping_mul(3)) & 7 == 7) {
                    prop_assert_eq!(done, None);
                } else {
                    prop_assert_eq!(done, Some(expected));
                }
            }
            OpcodeX86_64::FramelessImmediate { stack_size_in_bytes, saved_regs } => {
                unwound(&mut expected, &before, stack_size_in_bytes.into(), &saved_regs);
                prop_assert_eq!(done, Some(expected));
            }
            OpcodeX86_64::FramelessIndirect { immediate_offset_from_function_start, stack_adjust_in_bytes, saved_regs } => {
                let immediate = memory(start.wrapping_add(immediate_offset_from_function_start.into())) & 0xFFFF_FFFF;
                unwound(&mut expected, &before, immediate.wrapping_add(stack_adjust_in_bytes.into()), &saved_regs);
                prop_assert_eq!(done, Some(expected));
            }
            OpcodeX86_64::Null | OpcodeX86_64::Dwarf { .. } | OpcodeX86_64::InvalidFrameless | OpcodeX86_64::UnrecognizedKind(_) => prop_assert_eq!(done, None),
        }
    }
}

/// 別の読み方の述べる、枠の大きさ `size` の関数を戻った後。
fn unwound(expected: &mut Registers, before: &Registers, size: u64, saved: &[Option<RegisterNameX86_64>]) {
    let top = before.get(RSP).wrapping_add(size);
    let mut at = top.wrapping_sub(16);
    for register in saved.iter().rev().flatten() {
        expected.set(number(*register), memory(at));
        at = at.wrapping_sub(8);
    }
    expected.set(RSP, top);
    expected.ip = memory(top.wrapping_sub(8));
}
