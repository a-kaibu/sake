//! 一時ファイルの名前の性質。Windows との照合は guest/tmpname.c・guest/searchpath.c の縦断試験。

use proptest::prelude::*;
use sake_host::{FileToken, StorageError};
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{TempNaming, get_temp_file_name_a, get_temp_file_name_w};
use crate::volume::tests::{NAME, OUT, World};
use crate::volume::Kind;

impl TempNaming for World {
    fn tick_millis(&self) -> u64 {
        7
    }

    fn close_stored(&mut self, _: FileToken) {}
}

proptest! {
    #[test]
    fn a_given_number_is_answered_without_a_file(wide in any::<bool>(), number in 1_u32..0x1_0000) {
        let mut world = World::new("name", Ok(Kind::File));
        world.storage = Err(StorageError::IsDirectory);
        let row = if wide { get_temp_file_name_w } else { get_temp_file_name_a };
        prop_assert_eq!(row(&mut world, (Va::new(NAME), Va::new(NAME), Number(number), Va::new(OUT))), Ok(Answer::new(number)));
    }

    #[test]
    fn a_file_is_not_a_directory(wide in any::<bool>(), there in any::<bool>()) {
        let mut world = World::new("name", Ok(Kind::File));
        world.storage = if there { Ok(()) } else { Err(StorageError::NotFound) };
        let row = if wide { get_temp_file_name_w } else { get_temp_file_name_a };
        prop_assert_eq!(row(&mut world, (Va::new(NAME), Va::new(NAME), Number(0), Va::new(OUT))), Ok(Answer::fail(WinError::DIRECTORY, 0)));
    }

    #[test]
    fn a_failing_creation_stops(wide in any::<bool>()) {
        let mut world = World::new("name", Ok(Kind::File));
        world.storage = Err(StorageError::IsDirectory);
        let row = if wide { get_temp_file_name_w } else { get_temp_file_name_a };
        let answer = row(&mut world, (Va::new(NAME), Va::new(NAME), Number(0), Va::new(OUT)));
        prop_assert_eq!(answer, Err(Halt::Storage(StorageError::IsDirectory)));
    }
}
