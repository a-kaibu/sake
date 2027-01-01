use gimli::write::{Address, CallFrameInstruction, CommonInformationEntry, FrameDescriptionEntry};
use gimli::{BaseAddresses, CfaRule, Encoding, Format, LittleEndian, Register, RegisterRule, UnwindContext, UnwindSection as _};
use proptest::prelude::*;

use super::*;
use crate::dwarf::{Section, Sought};

fn instruction() -> impl Strategy<Value = CallFrameInstruction> {
    let register = (0u16..16).prop_map(Register);
    let offset = (-64i32..64).prop_map(|at| at.saturating_mul(8));
    prop_oneof![
        (register.clone(), 0i32..64).prop_map(|(register, at)| CallFrameInstruction::Cfa(register, at)),
        register.clone().prop_map(CallFrameInstruction::CfaRegister),
        (0i32..512).prop_map(CallFrameInstruction::CfaOffset),
        (register.clone(), offset.clone()).prop_map(|(register, at)| CallFrameInstruction::Offset(register, at)),
        (register.clone(), offset).prop_map(|(register, at)| CallFrameInstruction::ValOffset(register, at)),
        register.clone().prop_map(CallFrameInstruction::Restore),
        register.clone().prop_map(CallFrameInstruction::Undefined),
        register.clone().prop_map(CallFrameInstruction::SameValue),
        (register.clone(), register).prop_map(|(a, b)| CallFrameInstruction::Register(a, b)),
        Just(CallFrameInstruction::RememberState),
        Just(CallFrameInstruction::RestoreState),
        (0u32..32).prop_map(CallFrameInstruction::ArgsSize),
    ]
}

/// `instructions` を順の番地に置いた、関数一つの節。
fn described(instructions: &[(u32, CallFrameInstruction)]) -> Vec<u8> {
    let mut common = CommonInformationEntry::new(Encoding { format: Format::Dwarf32, version: 1, address_size: 8 }, 1, -8, Register(16));
    common.add_instruction(CallFrameInstruction::Cfa(Register(7), 8));
    common.add_instruction(CallFrameInstruction::Offset(Register(16), -8));
    let mut entry = FrameDescriptionEntry::new(Address::Constant(0x1000), 0x4000);
    for (at, instruction) in instructions {
        entry.add_instruction(*at, instruction.clone());
    }
    crate::written::section(common, entry)
}

/// 別の実装の行から求めた、呼んだ側のレジスタ。
fn reference(data: &[u8], pc: u64, before: &Registers) -> Option<Registers> {
    let section = gimli::EhFrame::new(data, LittleEndian);
    let bases = BaseAddresses::default().set_eh_frame(0);
    let entry = section.fde_for_address(&bases, pc, gimli::EhFrame::cie_from_offset).ok()?;
    let mut context = UnwindContext::new();
    let row = entry.unwind_info_for_address(&section, &bases, &mut context, pc).ok()?;
    let CfaRule::RegisterAndOffset { register, offset } = row.cfa() else { return None };
    let frame = before.get(usize::from(register.0)).wrapping_add_signed(*offset);
    let mut caller = *before;
    caller.set(RSP, frame);
    caller.ip = 0;
    for (register, rule) in row.registers() {
        let value = match rule {
            RegisterRule::Offset(offset) => memory(frame.wrapping_add_signed(*offset)),
            RegisterRule::ValOffset(offset) => frame.wrapping_add_signed(*offset),
            RegisterRule::Register(other) => before.get(usize::from(other.0)),
            RegisterRule::Undefined | RegisterRule::SameValue | RegisterRule::Expression(_) | RegisterRule::ValExpression(_) | RegisterRule::Architectural | RegisterRule::Constant(_) => continue,
        };
        if register.0 == 16 {
            caller.ip = value;
        } else {
            caller.set(usize::from(register.0), value);
        }
    }
    Some(caller)
}

fn memory(at: u64) -> u64 {
    at.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// 別の実装が覚えられる行の数を超えないか。
fn shallow(made: &[(u32, CallFrameInstruction)]) -> bool {
    let mut depth = 0u32;
    made.iter().all(|(_, instruction)| {
        if matches!(instruction, CallFrameInstruction::RememberState) {
            depth = depth.saturating_add(1);
        } else if matches!(instruction, CallFrameInstruction::RestoreState) {
            depth = depth.saturating_sub(1);
        }
        depth <= 3
    })
}

proptest! {
    #[test]
    fn instructions_give_the_rows_they_describe(made in prop::collection::vec((0u32..4, instruction()), 0..16).prop_filter("覚える行が多い", |made| shallow(made)), general: [u64; 16], into in 0u64..80) {
        let mut at = 0u32;
        let instructions: Vec<_> = made.into_iter().map(|(delta, instruction)| {
            at = at.saturating_add(delta);
            (at, instruction)
        }).collect();
        let data = described(&instructions);
        let pc = 0x1000u64.saturating_add(into);
        let before = Registers { general, ip: pc };
        let found = Section { data: &data, address: 0 }.find(Sought::Address(pc)).unwrap().unwrap();
        let done = found.stepped(pc, &before, |at| Some(memory(at))).map(|stepped| stepped.caller);
        // (覚えていない行へ戻す表は、どちらも断る)
        prop_assert_eq!(done, reference(&data, pc, &before));
    }

    #[test]
    fn a_damaged_section_is_refused_without_a_panic(data in prop::collection::vec(any::<u8>(), 0..120), address: u64) {
        let section = Section { data: &data, address: 0 };
        prop_assert!(matches!(section.find(Sought::Address(address)), Ok(_) | Err(Malformed)));
    }
}
