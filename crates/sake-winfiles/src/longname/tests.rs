//! 長い名前と短い名前の関数の性質。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_text::Wtf8;
use sake_winapi::args::DataLength;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{LongNames, get_long_path_name_a, get_long_path_name_w, get_short_path_name_a, get_short_path_name_w, stored_name};
use crate::directories::Directories;
use crate::volume::Kind;
use crate::volume::tests::{NAME, OUT, World};

type Named = fn(&mut dyn LongNames, (Va, Va, DataLength)) -> Result<Answer, Halt>;

impl LongNames for World {
    fn names(&mut self, _: &HostPath) -> Result<Vec<Wtf8>, Halt> {
        Ok(self.listed.clone())
    }
}

proptest! {
    #[test]
    fn the_long_form_takes_the_stored_spelling(name in "d[a-z]{0,7}") {
        let asked = format!("C:\\{name}");
        let stored = name.to_ascii_uppercase();
        let holding = || {
            let mut world = World::new(&asked, Ok(Kind::File));
            world.listed.push(Wtf8::from(stored.as_str()));
            world
        };
        let mut world = holding();
        prop_assert_eq!(stored_name(&mut world, &HostPath::new(Vec::new()), &Wtf8::from(name.as_str())), Ok(Wtf8::from(stored.as_str())));
        let expected = format!("C:\\{stored}");
        let length = u32::try_from(expected.len()).unwrap();
        prop_assert_eq!(get_long_path_name_w(&mut world, (Va::new(NAME), Va::new(OUT), DataLength(64))), Ok(Answer::new(length)));
        let written: Vec<u16> = expected.encode_utf16().collect();
        prop_assert_eq!(world.guest().read::<2>(Va::new(OUT.saturating_add(6))).map(u16::from_le_bytes).ok(), written.get(3).copied());
        let too_small = Ok(Answer::new(length.saturating_add(1)));
        prop_assert_eq!(get_short_path_name_w(&mut holding(), (Va::new(NAME), Va::new(OUT), DataLength(1))), too_small);
        let bytes: [Named; 2] = [get_long_path_name_a, get_short_path_name_a];
        for function in bytes {
            let mut world = holding();
            world.memory.extend((NAME..).zip(asked.bytes().chain([0])));
            prop_assert_eq!(function(&mut world, (Va::new(NAME), Va::new(OUT), DataLength(1))), too_small);
        }
    }
}
