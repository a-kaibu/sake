use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::Va;

use super::get_file_attributes_ex_w;
use crate::directories::Directories;
use crate::volume::Kind;
use crate::volume::tests::{NAME, OUT, World};

proptest! {
    /// ファイルは記憶域の長さ、ディレクトリは 0。属性は種類の通りで、水準が違えば何も書かない。
    #[test]
    fn a_file_reports_its_length_and_attributes(directory in any::<bool>(), level in 0_u32..2) {
        let kind = if directory { Kind::Directory } else { Kind::File };
        let mut world = World::new("name", Ok(kind));
        let answer = get_file_attributes_ex_w(&mut world, (Va::new(NAME), Number(level), Va::new(OUT)));
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(u32::from(level == 0)));
        let mut read = |at: u32| world.guest().read::<4>(Va::new(OUT.saturating_add(at))).map(u32::from_le_bytes).ok();
        let expected = |value: u32| Some(if level == 0 { value } else { 0xAAAA_AAAA });
        prop_assert_eq!(read(0), expected(if directory { 0x10 } else { 0x20 }));
        prop_assert_eq!(read(28), expected(0));
        prop_assert_eq!(read(32), expected(if directory { 0 } else { 5 }));
    }
}
