use sake_ordered::BTreeMap;

use proptest::prelude::*;

use kome::ProcessId;
use sake_winapi::args::{Bool32, Flags, Index, Reserved, ValueType};
use sake_winapi::guest::{Guest, Memory, Va};
use sake_winapi::step::Halt;

use super::{Pads, Switches, Version, about_pad, enable, get_audio_device_ids, get_battery_information, get_capabilities, get_dsound_audio_device_guids, get_keystroke};

/// 書かれたバイトを番地ごとに覚えるメモリ。
#[derive(Default)]
struct Image(BTreeMap<u32, u8>);

impl Memory for Image {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        for (address, byte) in (at.get()..).zip(into) {
            *byte = self.0.get(&address).copied().unwrap_or_default();
        }
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.0.extend((at.get()..).zip(bytes.iter().copied()));
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_every_call_follows_the_rules(number in 0..3_usize, on in 0..3_u32, user in prop_oneof![0..5_u32, Just(0xFF_u32), any::<u32>()], flags in 0..3_u32, first in 0..2_u32, second in 0..2_u32) {
        let version = [Version::V1_3, Version::V1_4, Version::V9_1_0][number];
        let (mut switches, mut memory) = (Switches::default(), Image::default());
        macro_rules! call {
            ($handler:ident, $args:expr) => {
                $handler(Pads { switches: &mut switches, version, guest: Guest::sole(&mut memory) }, $args).map(|answer| (answer.value, answer.error.is_some()))
            };
        }
        prop_assert_eq!(call!(enable, (Bool32(on),)), Ok((0, false)));
        let reporting = on != 0 || version == Version::V9_1_0;
        let absent = |valid: bool, clears: bool| if valid && user < 4 { (1167, clears) } else { (160, false) };
        let (user_at, out, other) = (Index(user), Va::new(first.saturating_mul(0x100)), Va::new(second.saturating_mul(0x200)));
        prop_assert_eq!(call!(about_pad, (user_at, out)), Ok(absent(first != 0, reporting)));
        prop_assert_eq!(call!(get_capabilities, (user_at, Flags(flags), out)), Ok(absent(first != 0 && flags <= 1, reporting)));
        prop_assert_eq!(call!(get_battery_information, (user_at, ValueType(0), out)), Ok(absent(first != 0, reporting)));
        let numbered = version == Version::V1_3 && user < 4 && first != 0;
        let stroke = if first == 0 { (160, false) } else if user == 0xFF { (4306, reporting) } else if numbered { (0, reporting) } else { absent(true, reporting) };
        prop_assert_eq!(call!(get_keystroke, (user_at, Reserved(0), out)), Ok(stroke));
        let both = first != 0 && second != 0;
        prop_assert_eq!(call!(get_dsound_audio_device_guids, (user_at, out, other)), Ok(absent(both, true)));
        prop_assert_eq!(call!(get_audio_device_ids, (user_at, Va::new(0), out, Va::new(0), other)), Ok(absent(both, true)));
        let mut written = BTreeMap::new();
        if first != 0 && user < 4 {
            written.extend([(0x100, 0), (0x101, 0)]);
        }
        if numbered {
            written.insert(0x106, user.to_le_bytes()[0]);
        }
        if both && version == Version::V9_1_0 {
            written.extend((0x100..0x110).chain(0x200..0x210).map(|at| (at, 0)));
        }
        prop_assert_eq!(&memory.0, &written);
    }
}
