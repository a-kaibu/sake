//! 検索の性質。Windows との照合は guest/findfile.c・guest/findfilew.c・guest/findex.c の縦断試験。

use proptest::prelude::*;
use sake_host::{HostPath, Listed, ListedKind, StorageError};
use sake_text::Wtf8;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::error::{INVALID_HANDLE_VALUE, WinError};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::finds::Finds;
use super::matching::marked_path;
use super::{Searching, dot_entries, ex_level, find_close, find_first_file_a, find_first_file_ex_a, find_first_file_ex_w, find_first_file_w, find_next_file_a, find_next_file_w};
use crate::volume::Kind;
use crate::volume::tests::{NAME, OUT, World, path};

impl Searching for World {
    fn list(&mut self, _: &HostPath) -> Result<Vec<Listed>, StorageError> {
        self.storage.map(|()| self.listed.iter().map(|name| Listed { name: name.clone(), kind: ListedKind::File { len: 3 } }).collect())
    }

    fn finds(&mut self) -> &mut Finds {
        &mut self.finds
    }
}

fn world(listed: &[&str]) -> World {
    let mut world = World::new("*", Ok(Kind::File));
    world.listed = listed.iter().map(|name| Wtf8::from(*name)).collect();
    world
}

proptest! {
    #[test]
    fn dots_are_listed_only_below_the_root(root in any::<bool>()) {
        prop_assert_eq!(dot_entries(root), if root { 0 } else { 2 });
    }

    #[test]
    fn only_the_measured_options_are_taken(level in 0_u32..4, search in 0_u32..3, filter in 0_u32..2, flags in 0_u32..4) {
        let known = search <= 1 && filter == 0 && (flags == 0 || flags == 2);
        prop_assert_eq!(ex_level(level, search, filter, flags).ok(), known.then_some(level < 2));
    }

    #[test]
    fn the_dot_names_are_the_directory_and_its_parent(name in "d[a-z]{0,7}", child in "d[a-z]{0,7}") {
        let dir = path(&[&name, &child]);
        prop_assert_eq!(marked_path(&dir, &Wtf8::from(".")), dir.folded());
        prop_assert_eq!(marked_path(&dir, &Wtf8::from("..")), path(&[&name]).folded());
    }

    #[test]
    fn a_search_returns_every_match_and_then_ends(wide in any::<bool>(), ex in any::<bool>()) {
        let mut world = world(&["a", "b"]);
        let (name, data) = (Va::new(NAME), Va::new(OUT));
        let first = if ex {
            let row = if wide { find_first_file_ex_w } else { find_first_file_ex_a };
            row(&mut world, (name, Number(1), data, Number(0), Va::new(0), Flags(0)))
        } else {
            let row = if wide { find_first_file_w } else { find_first_file_a };
            row(&mut world, (name, data))
        };
        let handle = first.map(|answer| answer.value).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let next = if wide { find_next_file_w } else { find_next_file_a };
        // `.`・`..`・a・b の四つ。
        for _ in 0..3 {
            prop_assert_eq!(next(&mut world, (Handle(handle), data)), Ok(Answer::new(1)));
        }
        prop_assert_eq!(next(&mut world, (Handle(handle), data)), Ok(Answer::fail(WinError::NO_MORE_FILES, 0)));
        prop_assert_eq!(find_close(&mut world, (Handle(handle),)), Ok(Answer::new(1)));
        prop_assert_eq!(find_close(&mut world, (Handle(handle),)), Ok(Answer::fail(WinError::CLOSED_FIND, 0)));
    }

    #[test]
    fn a_missing_directory_has_no_search(invalid in any::<bool>()) {
        let mut world = world(&[]);
        world.storage = Err(StorageError::PathNotFound);
        prop_assert_eq!(find_first_file_w(&mut world, (Va::new(NAME), Va::new(OUT))), Ok(Answer::fail(WinError::PATH_NOT_FOUND, INVALID_HANDLE_VALUE)));
        if invalid {
            prop_assert_eq!(find_close(&mut world, (Handle(INVALID_HANDLE_VALUE),)), Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
        }
    }
}
