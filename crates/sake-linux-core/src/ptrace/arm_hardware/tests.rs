use proptest::prelude::*;

use super::*;

/// 一つのスロットの書き込みの像。
fn image(slots: &[(u64, u32)]) -> Vec<u8> {
    let mut bytes = vec![0; HEADER_BYTES];
    for (address, control) in slots {
        bytes.extend(address.to_le_bytes().into_iter().chain(control.to_le_bytes()).chain([0; 4]));
    }
    bytes
}

/// 読み直したスロット `index` の (番地, 制御の欄)。
fn held(hardware: &ArmHardware, bank: Bank, index: usize) -> (u64, u32) {
    let bytes = hardware.image(bank);
    let at = index.saturating_mul(SLOT_BYTES).saturating_add(HEADER_BYTES);
    let address = bytes.get(at..at.saturating_add(8)).and_then(|part| <[u8; 8]>::try_from(part).ok()).unwrap();
    let control = bytes.get(at.saturating_add(8)..at.saturating_add(12)).and_then(|part| <[u8; 4]>::try_from(part).ok()).unwrap();
    (u64::from_le_bytes(address), u32::from_le_bytes(control))
}

/// 有効な監視点 (番地, 制御の欄, 監視するバイトの番地の並び, 向き)。
fn watch() -> impl Strategy<Value = (u64, u32, Vec<u64>, u32)> {
    (0_u64..32, 1_u32..=8, 0_u32..8, 1_u32..=3).prop_filter("8 バイトに収まる", |(_, length, first, _)| first.saturating_add(*length) <= 8).prop_map(|(unit, length, first, direction)| {
        let base = unit.saturating_mul(8);
        let mask = (1_u32 << length).saturating_sub(1) << first;
        let control = mask << 5 | direction << 3 | USER | 1;
        let bytes = (0..length).map(|byte| base.saturating_add(u64::from(first.saturating_add(byte)))).collect();
        (base, control, bytes, direction)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn written_slots_read_back_aligned((address, control, _, _) in watch()) {
        let mut hardware = ArmHardware::default();
        prop_assert_eq!(hardware.write(Bank::Watch, &image(&[(address, control)])), Ok(()));
        prop_assert_eq!(held(&hardware, Bank::Watch, 0), (address, control));
        prop_assert_eq!(held(&hardware, Bank::Watch, 1), (0, 0));
        prop_assert!(hardware.armed());
        // (カーネルの番地は置けず、手前の値は残る)
        prop_assert_eq!(hardware.write(Bank::Watch, &image(&[(LIMIT, control)])), Err(Errno::Invalid));
        prop_assert_eq!(held(&hardware, Bank::Watch, 0), (address, control));
    }

    #[test]
    fn accesses_hit_the_selected_bytes((address, control, bytes, direction) in watch(), at in 0_u64..280, length in 1_u64..20, write: bool) {
        let mut hardware = ArmHardware::default();
        hardware.write(Bank::Watch, &image(&[(address, control)])).unwrap();
        let touch = if write { Touch::Write } else { Touch::Read };
        let sees = direction == 3 || (write && direction == 2) || (!write && direction == 1);
        // (一バイトずつ確かめる)
        let wanted = (at..at.saturating_add(length)).find(|byte| sees && bytes.contains(byte));
        let span = Span { at, length };
        prop_assert_eq!(hardware.watched(touch, span), wanted);
        let mut stops = ArmHardware::default();
        stops.write(Bank::Break, &image(&[(address, 0x1E5)])).unwrap();
        let broken = (address..address.saturating_add(4)).contains(&at);
        prop_assert_eq!(stops.breaks_at(at), broken);
    }

    #[test]
    fn disabled_slots_never_hit(address in 0_u64..256, control: u32, at in 0_u64..256) {
        let mut hardware = ArmHardware::default();
        let aligned = address & !7;
        hardware.write(Bank::Watch, &image(&[(aligned, control & !1)])).unwrap();
        prop_assert!(!hardware.armed());
        let span = Span { at, length: 8 };
        prop_assert_eq!(hardware.watched(Touch::Write, span), None);
        prop_assert!(!hardware.breaks_at(at));
    }

    #[test]
    fn slots_beyond_the_cpu_have_no_space(count in 1_usize..=16, breaks: bool) {
        let mut hardware = ArmHardware::default();
        let (bank, room, control) = if breaks { (Bank::Break, 6, 0x1E5) } else { (Bank::Watch, 4, 0x1FF5) };
        let slots: Vec<(u64, u32)> = (0..count).map(|index| (u64::try_from(index).unwrap().saturating_mul(8), control)).collect();
        let wanted = if count <= room { Ok(()) } else { Err(Errno::NoSpace) };
        prop_assert_eq!(hardware.write(bank, &image(&slots)), wanted);
        // (手前のスロットは置いたまま)
        let last = count.min(room).saturating_sub(1);
        prop_assert_eq!(held(&hardware, bank, last).1, control);
    }
}
