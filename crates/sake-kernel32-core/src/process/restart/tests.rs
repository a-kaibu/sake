use proptest::prelude::*;
use sake_winapi::args::Flags;
use sake_winapi::guest::{Guest, Va};

use super::{NOT_REGISTERED, Registration, Restarting, register_restart, restart_settings, unregister_restart};
use crate::testing::Bytes;
use crate::thread::access::CURRENT_PROCESS;

const COMMAND: u32 = 0x2_0000;
const BUFFER: u32 = 0x3_0000;
const SIZE: u32 = 0x4_0000;
const OUT_FLAGS: u32 = 0x4_0004;

proptest! {
    /// 登録したコマンド行と旗がそのまま読め、忘れると E_NOT_FOUND。
    #[test]
    fn a_registration_is_read_back(command in proptest::collection::vec(1u16..0xD800, 0..20), flags in any::<u32>(), room in 0u32..24) {
        let mut memory = Bytes::default();
        let mut registered: Option<Registration> = None;
        let mut guest = Guest::sole(&mut memory);
        let units: Vec<u8> = command.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
        guest.write(Va::new(COMMAND), &units).unwrap();
        guest.write(Va::new(SIZE), &room.to_le_bytes()).unwrap();
        let registering = register_restart(Restarting { registered: &mut registered, guest }, (Va::new(COMMAND), Flags(flags)));
        prop_assert!(registering.is_ok());
        let asked = (CURRENT_PROCESS, Va::new(BUFFER), Va::new(SIZE), Va::new(OUT_FLAGS));
        let answer = restart_settings(Restarting { registered: &mut registered, guest: Guest::sole(&mut memory) }, asked).unwrap().value;
        let needed = u32::try_from(command.len()).unwrap().saturating_add(1);
        prop_assert_eq!(answer == 0, room >= needed);
        prop_assert_eq!(Guest::sole(&mut memory).read::<4>(Va::new(SIZE)).map(u32::from_le_bytes).ok(), Some(needed));
        prop_assert_eq!(Guest::sole(&mut memory).read::<4>(Va::new(OUT_FLAGS)).map(u32::from_le_bytes).ok(), Some(flags));
        let forgetting = unregister_restart(Restarting { registered: &mut registered, guest: Guest::sole(&mut memory) }, ());
        prop_assert!(forgetting.is_ok());
        let after = restart_settings(Restarting { registered: &mut registered, guest: Guest::sole(&mut memory) }, asked).unwrap().value;
        prop_assert_eq!(after, NOT_REGISTERED);
    }
}
