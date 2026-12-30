use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hbitmap, Hdc, Number};
use sake_winapi::guest::{Guest, Va};

use super::{Scanning, get_di_bits, set_di_bits};
use crate::canvas::fake::Fake;
use crate::dc::Hgdi;

const DC: u32 = 0x40;
const BITMAP: u32 = 0x41;
const INFO: u32 = 0x1000;
const SIDE: u32 = 4;

fn lent<'a>(table: &'a mut Fake, memory: &'a mut BTreeMap<u32, u8>) -> Scanning<'a> {
    let process = ProcessId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
    Scanning { table, guest: Guest::new(memory, process) }
}

/// 大きさ 40 の見出しだけを置く。
fn header() -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (INFO..INFO.wrapping_add(52)).map(|at| (at, 0)).collect();
    memory.insert(INFO, 40);
    memory
}

proptest! {
    #[test]
    fn asking_the_size_writes_the_header_and_caps_the_rows(lines in 0_u32..10) {
        let mut fake = Fake::default();
        fake.memory_dc((Hgdi(DC), Hgdi(BITMAP)), SIDE);
        let mut memory = header();
        let args = (Hdc(DC), Hbitmap(BITMAP), Number(0), Number(lines), Va::new(0), Va::new(INFO), Number(0));
        let found = get_di_bits(lent(&mut fake, &mut memory), args).map(|answer| answer.value);
        prop_assert_eq!(found.ok(), Some(lines.min(SIDE)));
        prop_assert_eq!(memory.get(&INFO.wrapping_add(4)).copied(), Some(4));
        prop_assert_eq!(memory.get(&INFO.wrapping_add(8)).copied(), Some(4));
    }

    #[test]
    fn null_handles_answer_zero(dc in proptest::sample::select(vec![0, DC])) {
        let (mut fake, mut memory) = (Fake::default(), BTreeMap::new());
        let args = (Hdc(dc), Hbitmap(0), Number(0), Number(1), Va::new(0), Va::new(0), Number(0));
        prop_assert_eq!(get_di_bits(lent(&mut fake, &mut memory), args).map(|answer| answer.value).ok(), Some(0));
        prop_assert_eq!(set_di_bits(lent(&mut fake, &mut memory), args).map(|answer| answer.value).ok(), Some(0));
    }
}
