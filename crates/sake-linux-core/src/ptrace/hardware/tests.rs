use proptest::prelude::*;

use crate::ptrace::Layout;

use super::*;

const LIMIT: u64 = 0x7FFF_FFFF_F000;

/// スロット `index` を有効にし、RW と LEN の欄を `field` にする DR7。
fn enabling(index: u32, field: u64) -> u64 {
    (1_u64 << index.saturating_mul(2)) | (field << index.saturating_mul(4).saturating_add(16))
}

/// (番地, RW と LEN の欄) の正しい組。
fn watch() -> impl Strategy<Value = (u64, u64)> {
    let length = prop_oneof![Just((0_u64, 1_u64)), Just((1, 2)), Just((2, 8)), Just((3, 4))];
    (0_u64..64, length, prop_oneof![Just(1_u64), Just(3)]).prop_map(|(unit, (code, bytes), direction)| (unit.saturating_mul(bytes), direction | code << 2))
}

fn armed(slots: &[(u64, u64)]) -> Hardware {
    let mut hardware = Hardware::default();
    let mut control = 0;
    for (index, (address, field)) in (0_u32..).zip(slots) {
        hardware.write(Poke { index: index.into(), value: *address }, LIMIT).unwrap();
        control |= enabling(index, *field);
    }
    hardware.write(Poke { index: 7, value: control }, LIMIT).unwrap();
    hardware
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn written_registers_read_back(index in 0_u64..9, value: u64) {
        let mut hardware = Hardware::default();
        prop_assert_eq!(hardware.read(6), 0xFFFF_0FF0);
        let wanted = match index {
            4 | 5 | 8 => Err(Errno::Io),
            0..4 if value >= LIMIT => Err(Errno::Invalid),
            // (全て無効の DR7 は何でも置ける。有効にするなら形が要る)
            7 => (0..4).filter(|at| enabled(value, *at)).try_for_each(|at| shape(value, at).map(|_| ())),
            _ => Ok(()),
        };
        prop_assert_eq!(hardware.write(Poke { index, value }, LIMIT), wanted);
        let left = match (wanted, index) {
            (Ok(()), _) => value,
            (Err(_), 6) => 0xFFFF_0FF0,
            (Err(_), _) => 0,
        };
        prop_assert_eq!(hardware.read(index), left);
    }

    #[test]
    fn used_slots_must_be_aligned_and_known(address in 0_u64..4096, index in 0_u32..4, field in 0_u64..16, on: bool, then in 0_u64..4096) {
        let mut hardware = Hardware::default();
        hardware.write(Poke { index: index.into(), value: address }, LIMIT).unwrap();
        let (direction, length) = (field & 3, [1, 2, 8, 4][usize::try_from(field >> 2).unwrap()]);
        let fine = (direction == 1 || direction == 3 || (direction == 0 && length == 1)) && address.is_multiple_of(length);
        // (番地を書いたスロットは、無効でも確かめる)
        let control = if on { enabling(index, field) } else { field << index.saturating_mul(4).saturating_add(16) };
        let poke = Poke { index: 7, value: control };
        prop_assert_eq!(hardware.write(poke, LIMIT).is_ok(), fine);
        let held = if fine { control } else { 0 };
        prop_assert_eq!(hardware.read(7), held);
        // (置いた長さに揃わない番地は置けない)
        let kept = if fine { length } else { 1 };
        let moved = Poke { index: index.into(), value: then };
        prop_assert_eq!(hardware.write(moved, LIMIT).is_ok(), then.is_multiple_of(kept));
    }

    #[test]
    fn accesses_hit_the_slots_that_overlap(slots in prop::collection::vec(watch(), 4), at in 0_u64..600, length in 0_u64..20, write: bool) {
        let hardware = armed(&slots);
        let touch = if write { Touch::Write } else { Touch::Read };
        let found = hardware.touched(touch, Span { at, length });
        for (index, (address, field)) in slots.iter().enumerate() {
            let bytes = [1, 2, 8, 4][usize::try_from(field >> 2).unwrap()];
            // (一バイトずつ確かめる)
            let overlaps = (at..at.saturating_add(length)).any(|byte| (*address..address.saturating_add(bytes)).contains(&byte));
            let wanted = overlaps && (write || field & 3 == 3);
            prop_assert_eq!(found.0 >> index & 1 == 1, wanted, "スロット {}", index);
        }
        prop_assert_eq!(found.merged(Hits::default()), found);
        prop_assert_eq!(found.is_empty(), found.0 == 0);
    }

    #[test]
    fn execution_hits_only_the_exact_address(address in 0_u64..4096, at in 0_u64..4096, index in 0_u32..4) {
        let mut hardware = Hardware::default();
        hardware.write(Poke { index: index.into(), value: address }, LIMIT).unwrap();
        hardware.write(Poke { index: 7, value: enabling(index, 0) }, LIMIT).unwrap();
        let hit = if at == address { Hits(1_u8 << index) } else { Hits::default() };
        prop_assert_eq!(hardware.executes(at), hit);
        let data = hardware.touched(Touch::Write, Span { at: address, length: 1 });
        prop_assert!(data.is_empty());
    }

    #[test]
    fn nothing_enabled_never_hits(at: u64, control: u64) {
        let mut hardware = Hardware::default();
        hardware.write(Poke { index: 7, value: control & !0xFF }, LIMIT).unwrap();
        prop_assert!(!hardware.armed());
        prop_assert!(hardware.executes(at).is_empty());
        let data = hardware.touched(Touch::Read, Span { at, length: 8 });
        prop_assert!(data.is_empty());
    }

    #[test]
    fn a_trap_replaces_the_status(before: u64, bits in 0_u8..16, single: bool) {
        let mut hardware = Hardware::default();
        hardware.write(Poke { index: 6, value: before }, LIMIT).unwrap();
        hardware.trapped(Hits(bits), if single { Stepped::Single } else { Stepped::Not });
        let wanted = 0xFFFF_0FF0 | u64::from(bits) | (u64::from(single) << 14);
        prop_assert_eq!(hardware.read(6), wanted);
    }

    #[test]
    fn debug_registers_are_in_struct_user(offset in 0_u64..1100) {
        let within = |first: u64, word: u64| (0..8).find(|index| (first.saturating_add(word.saturating_mul(*index))..first.saturating_add(word.saturating_mul(index.saturating_add(1)))).contains(&offset));
        prop_assert_eq!(Layout::I386.debug_register(offset), within(252, 4));
        prop_assert_eq!(Layout::X64.debug_register(offset), within(848, 8));
        prop_assert_eq!(Layout::Arm64.debug_register(offset), None);
        prop_assert!(Layout::X64.breakpoint_limit() < Layout::I386.breakpoint_limit());
    }

    #[test]
    fn only_repeated_string_instructions_repeat(before in prop::collection::vec(prop_oneof![Just(0x66_u8), Just(0x2E), Just(0x67)], 0..3), rep in prop_oneof![Just(None), Just(Some(0xF2_u8)), Just(Some(0xF3))], opcode: u8) {
        let mut code = before;
        code.extend(rep);
        code.push(opcode);
        let string = [0x6C, 0x6D, 0x6E, 0x6F, 0xA4, 0xA5, 0xA6, 0xA7, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xAF].contains(&opcode);
        let prefix = [0x26, 0x2E, 0x36, 0x3E, 0x64, 0x65, 0x66, 0x67, 0xF0, 0xF2, 0xF3].contains(&opcode);
        for layout in [Layout::I386, Layout::X64] {
            prop_assert_eq!(layout.repeats(&code), rep.is_some() && string && !prefix);
        }
        prop_assert!(!Layout::Arm64.repeats(&code));
    }

}
