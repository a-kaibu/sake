//! どの問い合わせでも成り立つ性質の試験。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Handle, Number};
use sake_winapi::guest::{Guest, Ptr, Va};

use super::{DEVICE_INFO, DEVICE_NAME, FAILED, PREPARSED_DATA, View, get_raw_input_device_info_a, get_raw_input_device_info_w, get_raw_input_buffer, get_raw_input_device_list, Pending, Waiting};
use crate::rawdata::{KEYBOARD_DEVICE, MOUSE_DEVICE, Origin, Raw};

/// 試験のメモリを持つプロセス。
const INSTANCE: InstanceId = InstanceId::new(1);
const SIZE_AT: u32 = 0x1000;
const DATA_AT: u32 = 0x2000;
/// 入れ物の後ろまで続くメモリの長さ。
const LONG: u32 = 0x400;
/// 入れ物の後ろの端。
const END: u32 = DATA_AT.saturating_add(LONG);

/// 0xAA で埋めた入れ物と、値 `room` の大きさのメモリ。
fn memory(room: u32) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (SIZE_AT..SIZE_AT.saturating_add(4)).chain(DATA_AT..END).map(|at| (at, 0xAA)).collect();
    for (at, byte) in (SIZE_AT..).zip(room.to_le_bytes()) {
        memory.insert(at, byte);
    }
    memory
}

/// 入れ物の先頭から書き替えた長さ。
fn written(memory: &BTreeMap<u32, u8>) -> u32 {
    (DATA_AT..END).rev().find(|at| memory.get(at) != Some(&0xAA)).map_or(0, |at| at.saturating_add(1).saturating_sub(DATA_AT))
}

/// 待っているマウスの入力の列。
struct Fake(Vec<Waiting>);

impl Pending for Fake {
    fn pending(&self) -> Vec<Waiting> {
        self.0.clone()
    }

    fn read(&mut self, serials: &[u64]) {
        self.0.retain(|one| !serials.contains(&one.serial));
    }
}

proptest! {
    /// 返り値は 0・失敗・書いた長さのどれかで、入れ物へは与えた大きさより先を書かない。
    #[test]
    fn queries_keep_the_rules(handle in 0usize..3, command in 0usize..4, room in 0u32..400, wide in any::<bool>(), data in any::<bool>()) {
        let handle = [MOUSE_DEVICE, KEYBOARD_DEVICE, 0x1234][handle % 3];
        let command = [DEVICE_NAME, DEVICE_INFO, PREPARSED_DATA, 5][command % 4];
        let mut memory = memory(room);
        let ask = if wide { get_raw_input_device_info_w } else { get_raw_input_device_info_a };
        let data_at = if data { DATA_AT } else { 0 };
        let view = View { queue: None, wide_program: false, guest: Guest::new(&mut memory, ProcessId::saved(1, NonZeroU32::MIN, INSTANCE)) };
        let answer = ask(view, (Handle(handle), Number(command), Va::new(data_at), Va::new(SIZE_AT))).map(|answer| answer.value);
        let Ok(value) = answer else { return Err(proptest::test_runner::TestCaseError::fail("halted")) };
        let unit = if wide && command == DEVICE_NAME { 2 } else { 1 };
        let written = written(&memory);
        if value == FAILED || !data {
            prop_assert_eq!(written, 0);
        } else {
            prop_assert_eq!(written, value.saturating_mul(unit));
            prop_assert!(value <= room);
        }
    }
    /// 並びは、数が足りて大きさが合う時だけ書き、書く長さは機器二つ分。
    #[test]
    fn lists_keep_the_rules(wide in any::<bool>(), size in 0u32..20, room in 0u32..5, list in any::<bool>()) {
        let entry = if wide { 16 } else { 8 };
        let mut memory = memory(room);
        let list_at = if list { DATA_AT } else { 0 };
        let view = View { queue: None, wide_program: wide, guest: Guest::new(&mut memory, ProcessId::saved(1, NonZeroU32::MIN, INSTANCE)) };
        let answer = get_raw_input_device_list(view, (Ptr::new(list_at.into()), Va::new(SIZE_AT), Number(size))).map(|answer| answer.value);
        let Ok(value) = answer else { return Err(proptest::test_runner::TestCaseError::fail("halted")) };
        let written = written(&memory);
        prop_assert_eq!(value == 2, size == entry && list && room >= 2);
        prop_assert_eq!(written, if value == 2 { 2u32.saturating_mul(entry) } else { 0 });
    }

    /// 読んだ数だけ列が減り、書く長さは読んだ数の分で入れ物を超えず、入るものが残る時は次が入らない。
    #[test]
    fn buffers_keep_the_rules(held in 0u64..4, room in 0u32..200) {
        let raw = Raw::Mouse { origin: Origin::Device, buttons: 0, dx: 1, dy: 1 };
        let mut fake = Fake((0..held).map(|serial| Waiting { serial, raw, wparam: 0 }).collect());
        let mut memory = memory(room);
        let view = View { queue: Some(&mut fake), wide_program: false, guest: Guest::new(&mut memory, ProcessId::saved(1, NonZeroU32::MIN, INSTANCE)) };
        let answer = get_raw_input_buffer(view, (Ptr::new(DATA_AT.into()), Va::new(SIZE_AT), Number(16))).map(|answer| answer.value);
        let Ok(value) = answer else { return Err(proptest::test_runner::TestCaseError::fail("halted")) };
        let each = 48u32;
        prop_assert_eq!(raw.wide_bytes(0).len(), 48);
        let fits = u64::from(room.checked_div(each).unwrap_or_default()).min(held);
        if held > 0 && fits == 0 {
            prop_assert_eq!(value, FAILED);
        } else {
            prop_assert_eq!(u64::from(value), fits);
        }
        prop_assert_eq!(u64::try_from(fake.0.len()).unwrap_or(u64::MAX), held.saturating_sub(fits));
        prop_assert_eq!(u64::from(written(&memory)), fits.saturating_mul(u64::from(each)));
    }
}
