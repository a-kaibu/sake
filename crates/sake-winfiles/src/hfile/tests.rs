//! 古いファイルの関数の性質。Windows との照合は guest/lfile.golden の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{Flags, Hfile, Offset, SeekOrigin};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{lclose, lcreat, llseek, lopen};
use crate::testing;
use crate::volume::Kind;
use crate::volume::tests::{NAME, World};

proptest! {
    #[test]
    fn opening_gives_a_handle(mode in 0_u32..3) {
        let mut world = World::new("name", Ok(Kind::File));
        let opened = lopen(&mut world, (Va::new(NAME), Flags(mode)));
        prop_assert_eq!(opened.map(|answer| answer.value), Ok(8));
        let made = lcreat(&mut world, (Va::new(NAME), Flags(0)));
        prop_assert_eq!(made.map(|answer| answer.value), Ok(8));
        let label = lcreat(&mut world, (Va::new(NAME), Flags(0x40)));
        prop_assert!(matches!(label, Ok(_) | Err(Halt::Refused(_))));
    }

    #[test]
    fn seeking_takes_three_origins(at in 0_u32..0x1000, origin in 3_u32..100) {
        let mut world = testing::World::new(0x2000);
        prop_assert_eq!(llseek(&mut world, (Hfile(testing::FILE), Offset(at), SeekOrigin(0))), Ok(Answer::new(at)));
        prop_assert_eq!(llseek(&mut world, (Hfile(testing::FILE), Offset(at), SeekOrigin(origin))), Ok(Answer::new(u32::MAX)));
    }

    /// 閉じれば 0、開いていないハンドルは HFILE_ERROR。
    #[test]
    fn closing_answers_zero_or_the_error_value(wrong in 0x400_u32..0x800) {
        let mut world = crate::locking::tests::World::new();
        let handle = world.handles.insert(sake_kernel32_core::handles::Object::Null).unwrap();
        prop_assert_eq!(lclose(&mut world, (Hfile(handle.0),)), Ok(Answer::new(0)));
        let refused = Answer::fail(sake_winapi::error::WinError::INVALID_HANDLE, u32::MAX);
        prop_assert_eq!(lclose(&mut world, (Hfile(wrong),)), Ok(refused));
    }
}
