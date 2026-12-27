//! 名前の変換の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{State, map_guid_to_short_name, map_schema_to_name, map_short_name_to_guid};
use crate::listed::Listed;

const FORMAT: u32 = 0x1000;
const NAME: u32 = 0x2000;
const OUT: u32 = 0x3000;
const COUNT: u32 = 0x4000;
const XMP: [u8; 16] = [7; 16];
const NAMES: &[([u8; 16], &str)] = &[(XMP, "xmp"), ([8; 16], "png")];
const SCHEMAS: &[(&str, &str)] = &[("urn:a", "a")];

fn memory(format: [u8; 16], text: &str) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    let wide = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
    for (at, byte) in (FORMAT..).zip(format).chain((NAME..).zip(wide)) {
        memory.insert(at, byte);
    }
    for at in (OUT..OUT + 64).chain(COUNT..COUNT + 4) {
        memory.insert(at, 0xcc);
    }
    memory
}

fn state<'a>(listed: &'a mut Listed, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    State { listed, names: NAMES, schemas: SCHEMAS, guest }
}

/// 答えの値と、最後のエラーを 0 にしたか。
fn parts(answer: Result<Answer, Halt>) -> Option<(u32, bool)> {
    answer.ok().map(|answer| (answer.value, answer.error == Some(WinError::SUCCESS)))
}

proptest! {
    #[test]
    fn a_name_is_copied_into_its_room(room in 0u32..8) {
        let mut memory = memory(XMP, "");
        let mut listed = Listed::Nothing;
        let args = (Va::new(FORMAT), DataLength(room), Va::new(OUT), Va::new(COUNT));
        let answered = map_guid_to_short_name(state(&mut listed, &mut memory), args);
        let value = match room {
            0 => 0x8007_0057,
            1..4 => 0x8007_007a,
            _ => 0,
        };
        prop_assert_eq!(parts(answered), Some((value, true)));
        prop_assert_eq!(listed, Listed::Everything);
    }

    #[test]
    fn a_short_name_is_found_in_any_case(upper in any::<bool>(), known in any::<bool>()) {
        let name = if known { "xmp" } else { "gif" };
        let asked = if upper { name.to_ascii_uppercase() } else { name.to_owned() };
        let mut memory = memory(XMP, &asked);
        let mut listed = Listed::Everything;
        let answered = map_short_name_to_guid(state(&mut listed, &mut memory), (Va::new(NAME), Va::new(OUT)));
        prop_assert_eq!(parts(answered), Some((if known { 0 } else { 0x8898_2f40 }, false)));
        prop_assert_eq!(memory.get(&OUT).copied(), Some(if known { 7 } else { 0xcc }));
    }

    #[test]
    fn only_xmp_formats_know_schemas(xmp in any::<bool>()) {
        let mut memory = memory(if xmp { XMP } else { [8; 16] }, "urn:a");
        let mut listed = Listed::Nothing;
        let args = (Va::new(FORMAT), Va::new(NAME), DataLength(8), Va::new(OUT), Va::new(COUNT));
        let answered = map_schema_to_name(state(&mut listed, &mut memory), args);
        prop_assert_eq!(parts(answered), Some((if xmp { 0 } else { 0x8898_2f40 }, false)));
        prop_assert_eq!(listed, Listed::Nothing);
    }
}
