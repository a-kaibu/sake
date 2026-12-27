use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;

/// 情報の物、出力先、数の出力先。
const THIS: ComObject = ComObject(0x1000);
const OUT: u32 = 0x4000;
const COUNT: u32 = 0x5000;

/// 三つの成分と、色のプロファイルを持つ情報。
static SHOWN: Info = Info { guid: [7; 16], name: "24bpp BGR", bits: 24, masks: &[&[0xff, 0, 0], &[0, 0xff, 0], &[0, 0, 0xff]], clear: false, numeric: 1, profiled: true };

struct One;

impl Infos for One {
    fn info(&self, at: u32) -> Option<&'static Info> {
        (at == THIS.0).then_some(&SHOWN)
    }
}

struct World(BTreeMap<u32, u8>);

impl World {
    fn new() -> Self {
        let mut memory = BTreeMap::new();
        for at in (OUT..OUT + 0x100).chain(COUNT..COUNT + 4) {
            memory.insert(at, 0xcc);
        }
        Self(memory)
    }

    fn call(&mut self, call: impl FnOnce(State<'_>) -> Result<Answer, Halt>) -> Result<u32, Halt> {
        let guest = Guest::new(&mut self.0, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        call(State { infos: &One, guest }).map(|answer| answer.value)
    }

    fn bytes(&self, at: u32, len: u32) -> Vec<u8> {
        (0..len).map(|i| *self.0.get(&at.wrapping_add(i)).unwrap()).collect()
    }

    fn word(&self, at: u32) -> u32 {
        u32::from_le_bytes(self.bytes(at, 4).try_into().unwrap())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 名前は、置き場が足りるときだけ終わりの 0 まで写る。長さはいつも書く。
    #[test]
    fn names_fit_or_are_refused(room in 0_u32..32, placed in any::<bool>()) {
        let mut world = World::new();
        let buffer = if placed { OUT } else { 0 };
        let answered = world.call(|state| get_friendly_name(state, (THIS, DataLength(room), Va::new(buffer), Va::new(COUNT)))).unwrap();
        prop_assert_eq!(world.word(COUNT), 10);
        let expected = if (room == 0) == placed { 0x8007_0057 } else if room == 0 || room >= 10 { 0 } else { 0x8898_2F8C };
        prop_assert_eq!(answered, expected);
        let written: Vec<u8> = "24bpp BGR\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let kept = if placed && room >= 10 { written } else { vec![0xcc; 20] };
        prop_assert_eq!(world.bytes(OUT, 20), kept);
    }

    /// 語と GUID は出力先へ書き、NULL は E_INVALIDARG で何も書かない。
    #[test]
    fn words_are_written(placed in any::<bool>()) {
        let out = Va::new(if placed { OUT } else { 0 });
        let mut world = World::new();
        let words = [
            (world.call(|state| get_component_type(state, (THIS, out))), 0x20),
            (world.call(|state| get_signing_status(state, (THIS, out))), 1),
            (world.call(|state| get_bits_per_pixel(state, (THIS, out))), 24),
            (world.call(|state| get_channel_count(state, (THIS, out))), 3),
            (world.call(|state| supports_transparency(state, (THIS, out))), 0),
            (world.call(|state| get_numeric_representation(state, (THIS, out))), 1),
        ];
        for (answered, _) in words {
            prop_assert_eq!(answered.unwrap(), if placed { 0 } else { 0x8007_0057 });
        }
        let mut last = World::new();
        for (call, word) in [
            (world.call(|state| get_component_type(state, (THIS, out))).map(|_| world.word(OUT)), 0x20),
            (last.call(|state| get_numeric_representation(state, (THIS, out))).map(|_| last.word(OUT)), 1),
        ] {
            prop_assert_eq!(call.unwrap(), if placed { word } else { 0xcccc_cccc });
        }
        let mut world = World::new();
        world.call(|state| get_guid(state, (THIS, out))).unwrap();
        let guid = if placed { 7 } else { 0xcc };
        prop_assert_eq!(world.bytes(OUT, 16), vec![guid; 16]);
        world.call(|state| get_vendor_guid(state, (THIS, out))).unwrap();
        let vendor = if placed { vec![0xca, 0x49, 0xe7, 0xf0] } else { vec![0xcc; 4] };
        prop_assert_eq!(world.bytes(OUT, 4), vendor);
        let other = ComObject(0x9000);
        let stopped = Err(Halt::Refused(WindowscodecsCase::NotWicObject.into()));
        prop_assert_eq!(world.call(|state| get_component_type(state, (other, out))), stopped);
    }

    /// 作者と版の文字列は、長さを書いてから足りる置き場に写る。
    #[test]
    fn author_and_version_are_written(room in 10_u32..32) {
        let mut world = World::new();
        let author = world.call(|state| get_author(state, (THIS, DataLength(room), Va::new(OUT), Va::new(COUNT))));
        prop_assert_eq!(author.unwrap(), 0);
        prop_assert_eq!(world.word(COUNT), 10);
        let written: Vec<u8> = "Microsoft\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        prop_assert_eq!(world.bytes(OUT, 20), written);
        let version = world.call(|state| get_version(state, (THIS, DataLength(room), Va::new(OUT), Va::new(COUNT))));
        prop_assert_eq!(version.unwrap(), 0);
        prop_assert_eq!(world.word(COUNT), 0);
    }

    /// 色の文脈は、NULL なら E_INVALIDARG、プロファイルを持つ形式は止まる。
    #[test]
    fn a_color_context_is_refused(placed in any::<bool>()) {
        let mut world = World::new();
        let out = Va::new(if placed { OUT } else { 0 });
        let expected = if placed { Err(Halt::Refused(WindowscodecsCase::ColorProfile.into())) } else { Ok(0x8007_0057) };
        prop_assert_eq!(world.call(|state| get_color_context(state, (THIS, out))), expected);
    }

    /// 覆いは成分の中だけにあり、足りる置き場にだけ写る。
    #[test]
    fn masks_fit_or_are_refused(channel in 0_u32..6, room in 0_u32..6) {
        let mut world = World::new();
        let answered = world.call(|state| get_channel_mask(state, (THIS, Index(channel), DataLength(room), Va::new(OUT), Va::new(COUNT)))).unwrap();
        prop_assert_eq!(answered == 0, channel < 3 && room >= 3);
        if answered == 0 {
            let mask = (0..3).map(|i| if i == channel { 0xff } else { 0 }).collect::<Vec<u8>>();
            prop_assert_eq!(world.bytes(OUT, 3), mask);
        }
    }
}
