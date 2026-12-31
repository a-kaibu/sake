use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Capacity, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{Portable, WordOut};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{Modules, enum_process_modules};
use crate::cases::Kernel32Case;

const OUT: u32 = 0x1000;
const NEEDED: u32 = 0x2000;

struct World {
    memory: BTreeMap<u32, u8>,
    bases: Vec<u32>,
}

impl Modules for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn bases(&mut self) -> Result<Vec<u32>, Halt> {
        Ok(self.bases.clone())
    }
}

proptest! {
    /// 入れ物には収まるハンドルだけを丸ごと書き、端数と後ろに触らない。要る大きさはいつも全ての分。
    #[test]
    fn whole_handles_fill_the_room(bases in prop::collection::vec(any::<u32>(), 0..6), size in 0_u32..60, wide: bool) {
        let (width, each) = if wide { (Word::Wide, 8_usize) } else { (Word::Narrow, 4) };
        let mut world = World { memory: (OUT..).take(64).chain((NEEDED..).take(4)).map(|at| (at, 0xEE)).collect(), bases };
        let out = WordOut::from_slot(u64::from(OUT), width).unwrap();
        let answer = enum_process_modules(&mut world, (Handle(u32::MAX), out, Capacity(size), Va::new(NEEDED)));
        prop_assert_eq!(answer, Ok(Answer::new(1)));
        let mut encoded: Vec<Vec<u8>> = world.bases.iter().map(|base| base.to_le_bytes().to_vec()).collect();
        for word in &mut encoded {
            word.resize(each, 0);
        }
        let needed = u32::try_from(encoded.concat().len()).unwrap();
        let room = usize::try_from(size).unwrap();
        encoded.truncate(room.div_euclid(each));
        let mut expected = encoded.concat();
        expected.resize(64, 0xEE);
        prop_assert_eq!(world.guest().read_vec(Va::new(OUT), 64), Ok(expected));
        prop_assert_eq!(world.guest().read_vec(Va::new(NEEDED), 4), Ok(needed.to_le_bytes().to_vec()));
    }

    /// NULL のプロセスは失敗し、疑似ハンドルでない他のプロセスは断る。どちらも何も書かない。
    #[test]
    fn only_the_own_process_is_listed(process in 0_u32..u32::MAX) {
        let mut world = World { memory: BTreeMap::new(), bases: vec![1] };
        let answer = enum_process_modules(&mut world, (Handle(process), WordOut::narrow(Va::new(OUT)), Capacity(4), Va::new(NEEDED)));
        let expected = if process == 0 { Ok(Answer::fail(WinError::INVALID_HANDLE, 0)) } else { Err(Halt::Refused(Kernel32Case::OtherProcessModules.into())) };
        prop_assert_eq!(answer, expected);
        prop_assert!(world.memory.is_empty());
    }
}
