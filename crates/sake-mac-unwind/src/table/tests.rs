use gimli::write::{Address, CallFrameInstruction, CommonInformationEntry, FrameDescriptionEntry};
use gimli::{Encoding, Format, Register};
use proptest::prelude::*;

use super::*;
use crate::{RBP, RSP};

/// `push rbp; mov rbp, rsp` の関数一つの `__eh_frame`。
fn described(start: u64, length: u32, personality: Option<u64>, lsda: Option<u64>) -> Vec<u8> {
    let mut common = CommonInformationEntry::new(Encoding { format: Format::Dwarf32, version: 1, address_size: 8 }, 1, -8, Register(16));
    common.personality = personality.map(|address| (gimli::DW_EH_PE_absptr, Address::Constant(address)));
    common.lsda_encoding = lsda.map(|_| gimli::DW_EH_PE_absptr);
    common.add_instruction(CallFrameInstruction::Cfa(Register(7), 8));
    common.add_instruction(CallFrameInstruction::Offset(Register(16), -8));
    let mut entry = FrameDescriptionEntry::new(Address::Constant(start), length);
    entry.lsda = lsda.map(Address::Constant);
    entry.add_instruction(1, CallFrameInstruction::CfaOffset(16));
    entry.add_instruction(1, CallFrameInstruction::Offset(Register(6), -16));
    entry.add_instruction(4, CallFrameInstruction::CfaRegister(Register(6)));
    crate::written::section(common, entry)
}

proptest! {
    #[test]
    fn a_described_function_is_unwound(start in 0x10_0000u64..0x20_0000, length in 16u32..200, into in 4u64..16, frame in (1u64..1 << 30).prop_map(|at| at.saturating_mul(16)), personality in prop::option::of(1u64..1 << 40), lsda in prop::option::of(1u64..1 << 40), elsewhere: u64) {
        let data = described(start, length, personality, lsda);
        let eh_frame = Section { data: &data, address: 0x40_0000 };
        let tables = Tables { base: 0x10_0000, unwind_info: &[], eh_frame };
        let pc = start.saturating_add(into);
        let found = tables.frame(pc).unwrap().unwrap();
        prop_assert_eq!(found.start, start);
        prop_assert_eq!(found.personality, personality.map(Personality::At));
        prop_assert_eq!(found.lsda, lsda.map(Personality::At));
        let mut before = Registers::default();
        before.set(RBP, frame);
        before.set(RSP, frame.saturating_sub(64));
        let stack = move |at| if at == frame { Some(0x1111u64) } else { (at == frame.saturating_add(8)).then_some(elsewhere) };
        let caller = tables.caller(&found, pc, &before, stack).unwrap().caller;
        prop_assert_eq!((caller.get(RBP), caller.get(RSP), caller.ip), (0x1111, frame.saturating_add(16), elsewhere));
        prop_assert_eq!(tables.frame(start.saturating_add(u64::from(length))).unwrap(), None);
    }

    #[test]
    fn frames_are_found_in_either_table(offset in 0x1000u32..0x2000, frame in (1u64..1 << 30).prop_map(|at| at.saturating_mul(16))) {
        // (関数一つの普通の頁: rbp の枠を作る関数)
        let mut unwind_info = Vec::new();
        for word in [1u32, 28, 0, 28, 0, 28, 2, 0x1000, 52, 52, 0x2000, 0, 52, 2, 8 | 1 << 16, 0x1000, 0x0100_0000] {
            unwind_info.extend_from_slice(&word.to_le_bytes());
        }
        let base = 0x10_0000;
        let tables = Tables { base, unwind_info: &unwind_info, eh_frame: Section { data: &[], address: 0 } };
        let pc = base + u64::from(offset);
        let found = tables.frame(pc).unwrap().unwrap();
        prop_assert_eq!(found.start, base + 0x1000);
        let mut before = Registers::default();
        before.set(RBP, frame);
        let caller = tables.caller(&found, pc, &before, Some).unwrap().caller;
        prop_assert_eq!((caller.get(RBP), caller.get(RSP), caller.ip), (frame, frame.saturating_add(16), frame.saturating_add(8)));
        prop_assert_eq!(tables.frame(base).unwrap(), None);
    }
}
