//! 移す・写す処理の性質。Windows との照合は guest/movecopy.c・guest/movecopyw.c の縦断試験。

use crate::relocating::Move;
use proptest::prelude::*;
use sake_host::{FileIdentity, FoldedPath, HostPath, Relocation, StorageError};
use sake_winapi::encoding::Encoding;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::linking::{create_hard_link_a, create_hard_link_w, create_symbolic_link_a, create_symbolic_link_w};
use super::copy::{copy_file_a, copy_file_w, copy_pair};
use super::moving::{move_file_a, move_file_ex, move_file_w, move_pair};
use super::rules::{into_itself, only_target_blocked};
use super::{Pair, Relocating, length_before, length_of, read_pair, same_file};
use crate::files::{Obstacle, Opening};
use crate::volume::Kind;
use crate::volume::tests::{NAME, World, path};

impl Relocating for World {
    fn shift(&mut self, _: &HostPath, _: &HostPath, _: Relocation) -> Result<u64, StorageError> {
        self.storage.map(|()| 5)
    }

    fn link(&mut self, _: &HostPath, _: &HostPath) -> Result<(), StorageError> {
        self.storage
    }

    fn identity(&mut self, _: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        Ok(None)
    }

    fn obstacle(&mut self, _: &FoldedPath, _: Opening) -> Option<Obstacle> {
        None
    }

    fn mapped_below(&self, _: &FoldedPath) -> bool {
        false
    }

    fn mapped(&self, _: &FoldedPath) -> Option<u32> {
        None
    }

    fn watching(&self) -> bool {
        false
    }

    fn moved_mapping(&mut self, _: &FoldedPath, _: &FoldedPath) {}

    fn told_move(&mut self, _: (&FoldedPath, &FoldedPath), _: Kind, _: Move) -> Result<(), Halt> {
        Ok(())
    }

    fn told_copy(&mut self, _: &FoldedPath, _: Option<u64>, _: u64) -> Result<(), Halt> {
        Ok(())
    }
}

fn world() -> World {
    World::new("name", Ok(Kind::File))
}

proptest! {
    #[test]
    fn a_directory_never_goes_into_itself(name in "d[a-z]{0,7}", child in "d[a-z]{0,7}") {
        let parent = path(&[&name]).folded();
        let below = path(&[&name, &child]).folded();
        prop_assert!(into_itself(&parent, &below));
        prop_assert!(!into_itself(&below, &parent));
        prop_assert!(!into_itself(&parent, &parent));
    }

    #[test]
    fn a_moved_pair_answers_as_the_storage_does(from in "d[a-z]{0,7}", to in "e[a-z]{0,7}", there in any::<bool>(), replace in any::<bool>()) {
        let mut world = world();
        world.storage = if there { Ok(()) } else { Err(StorageError::NotFound) };
        let pair = Pair { from: path(&[&from]), to: path(&[&to]) };
        let expected = if there { Answer::new(1) } else { Answer::fail(WinError::FILE_NOT_FOUND, 0) };
        prop_assert_eq!(move_pair(&mut world, &pair, replace), Ok(expected));
    }

    #[test]
    fn a_file_is_never_copied_onto_itself(name in "d[a-z]{0,7}", fail in any::<bool>()) {
        let mut world = world();
        let pair = Pair { from: path(&[&name]), to: path(&[&name]) };
        let error = if fail { WinError::FILE_EXISTS } else { WinError::SHARING_VIOLATION };
        prop_assert_eq!(copy_pair(&mut world, &pair, fail), Ok(Answer::fail(error, 0)));
    }

    #[test]
    fn a_copy_to_another_name_succeeds(from in "d[a-z]{0,7}", to in "e[a-z]{0,7}", fail in any::<bool>()) {
        let mut world = world();
        let pair = Pair { from: path(&[&from]), to: path(&[&to]) };
        prop_assert_eq!(copy_pair(&mut world, &pair, fail), Ok(Answer { error: Some(WinError::SUCCESS), ..Answer::new(1) }));
    }

    #[test]
    fn lengths_come_from_the_storage_when_nothing_is_open(there in any::<bool>()) {
        let mut world = world();
        world.storage = if there { Ok(()) } else { Err(StorageError::NotFound) };
        prop_assert_eq!(length_of(&mut world, &path(&["x"])).ok(), there.then_some(5));
        // 通知が一つも無ければ、記憶域を調べない。
        prop_assert_eq!(length_before(&mut world, &path(&["x"])), Ok(None));
    }

    #[test]
    fn only_equal_names_are_the_same_file_without_links(left in "d[a-z]{0,7}", right in "d[a-z]{0,7}") {
        let mut world = world();
        let (a, b) = (path(&[&left]), path(&[&right]));
        prop_assert_eq!(same_file(&mut world, &a, &b), Ok(a.folded() == b.folded()));
    }

    #[test]
    fn two_names_are_read_in_order(wide in any::<bool>()) {
        let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
        let pair = read_pair(&mut world(), chars, Va::new(NAME), Va::new(NAME)).map(|read| read.map(|pair| pair.from == pair.to));
        prop_assert_eq!(pair, Ok(Ok(true)));
    }

    #[test]
    fn every_row_reads_its_names(wide in any::<bool>(), flags in 0_u32..2) {
        let names = (Va::new(NAME), Va::new(NAME));
        let moved = if wide { move_file_w } else { move_file_a };
        prop_assert_eq!(moved(&mut world(), names), Ok(Answer::new(1)));
        let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
        prop_assert_eq!(move_file_ex(&mut world(), chars, (names.0, names.1, Flags(flags))), Ok(Answer::new(1)));
        let copied = if wide { copy_file_w } else { copy_file_a };
        let same = Answer::fail(WinError::SHARING_VIOLATION, 0);
        prop_assert_eq!(copied(&mut world(), (names.0, names.1, sake_winapi::args::Bool32(0))), Ok(same));
    }

    #[test]
    fn a_hard_link_answers_as_the_storage_does(wide in any::<bool>(), there in any::<bool>()) {
        let mut world = world();
        world.storage = if there { Ok(()) } else { Err(StorageError::NotFound) };
        let row = if wide { create_hard_link_w } else { create_hard_link_a };
        let expected = if there { Answer::new(1) } else { Answer::fail(WinError::FILE_NOT_FOUND, 0) };
        prop_assert_eq!(row(&mut world, (Va::new(NAME), Va::new(NAME), Va::new(0))), Ok(expected));
    }

    #[test]
    fn a_symbolic_link_needs_the_privilege(wide in any::<bool>(), missing in any::<bool>()) {
        let row = if wide { create_symbolic_link_w } else { create_symbolic_link_a };
        let target = if missing { Va::new(0) } else { Va::new(NAME) };
        let error = if missing { WinError::INVALID_PARAMETER } else { WinError::PRIVILEGE_NOT_HELD };
        prop_assert_eq!(row(&mut world(), (Va::new(NAME), target, Flags(0))), Ok(Answer::fail(error, 0)));
    }
}

proptest! {
    #[test]
    fn prop_only_the_target_is_blamed_when_the_source_is_free(source in proptest::option::of(prop_oneof![Just(Obstacle::Sharing), Just(Obstacle::Vanishing)]), target in proptest::option::of(prop_oneof![Just(Obstacle::Sharing), Just(Obstacle::Vanishing)])) {
        prop_assert_eq!(only_target_blocked(source, target), source.is_none() && target.is_some());
    }
}
