//! ディスクの上の名前の関数の性質。

use proptest::prelude::*;
use sake_kernel32_core::handles::{FileKey, Object};
use sake_winapi::args::{DataLength, Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::{FinalPaths, get_final_path_name_by_handle_a, get_final_path_name_by_handle_w};
use crate::changing::rules::NAME_ONLY;
use crate::directories::Directories;
use crate::files::Files;
use crate::volume::Kind;
use crate::volume::tests::{OUT, World, path};

/// 開いたディレクトリでないハンドル。
const PIPE: u32 = 0xF000;

impl FinalPaths for World {
    fn opened(&self, handle: Handle) -> Option<Object> {
        let key = FileKey::new(handle.0);
        match handle.0 {
            PIPE => Some(Object::Null),
            _ => self.table.directory(key).map(|_| Object::Directory(key)),
        }
    }

    fn open_files(&self) -> &Files {
        &self.table
    }
}

proptest! {
    /// 開いたときの綴りでなく置かれた綴りを答え、収まらなければ書かない。
    #[test]
    fn the_name_takes_the_stored_spelling(name in "d[a-z]{0,7}") {
        let stored = name.to_ascii_uppercase();
        let mut world = World::new("C:\\", Ok(Kind::Directory));
        world.listed.push(stored.as_str().into());
        let key = world.table.open_directory(path(&[name.as_str()]).folded(), NAME_ONLY);
        let number = (0..64).find(|number| FileKey::new(*number) == key).unwrap();
        let expected = format!("\\\\?\\C:\\{stored}");
        let length = u32::try_from(expected.len()).unwrap();
        let asked = |size| (Handle(number), Va::new(OUT), DataLength(size), Flags(0));
        let untouched = world.memory.get(&OUT).copied();
        let short = get_final_path_name_by_handle_w(&mut world, asked(length)).unwrap();
        prop_assert_eq!((short.value, short.error), (length.saturating_add(1), Some(WinError::NOT_ENOUGH_MEMORY)));
        prop_assert_eq!(world.memory.get(&OUT), untouched.as_ref());
        let written = get_final_path_name_by_handle_w(&mut world, asked(length.saturating_add(1))).unwrap();
        prop_assert_eq!((written.value, written.error), (length, Some(WinError::SUCCESS)));
        let first: [u8; 2] = world.guest().read(Va::new(OUT.saturating_add(14))).unwrap();
        prop_assert_eq!(Some(u16::from_le_bytes(first)), expected.encode_utf16().nth(7));
        let ansi = get_final_path_name_by_handle_a(&mut world, asked(0)).unwrap();
        prop_assert_eq!(ansi.value, length);
    }

    /// 旗の誤りはハンドルより先で、ディレクトリでもファイルでもないハンドルは 0。
    #[test]
    fn other_handles_and_flags_answer_nothing(handle in 0x100_u32..0x200) {
        let mut world = World::new("C:\\", Ok(Kind::Directory));
        let unknown = get_final_path_name_by_handle_w(&mut world, (Handle(handle), Va::new(OUT), DataLength(64), Flags(0))).unwrap();
        prop_assert_eq!((unknown.value, unknown.error), (0, Some(WinError::INVALID_HANDLE)));
        let both = get_final_path_name_by_handle_a(&mut world, (Handle(handle), Va::new(OUT), DataLength(64), Flags(3))).unwrap();
        prop_assert_eq!((both.value, both.error), (0, Some(WinError::INVALID_PARAMETER)));
        prop_assert!(get_final_path_name_by_handle_w(&mut world, (Handle(PIPE), Va::new(OUT), DataLength(64), Flags(0))).is_err());
    }
}
