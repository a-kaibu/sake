//! ディレクトリと削除と現在のディレクトリの処理の性質。Windows との照合は guest/folders.c・guest/curdir.c の縦断試験。

use proptest::prelude::*;
use sake_host::{Change, FileToken, FoldedPath, HostPath, StorageError};
use sake_kernel32_core::files::chars::Chars;
use sake_text::Wtf8;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::{Answer, Halt};

use super::current::{move_to, set_current_directory_a, set_current_directory_w};
use super::rules::{Doing, permits, plain_security, too_long_to_create};
use super::{Changing, change_name, change_path, create_directory_w, delete_file_a, delete_file_w, file_removed, remove_directory_a, remove_directory_w, create_directory_a};
use crate::directories::Directories;
use crate::files::{Access, Files, Obstacle, Opening, Share, obstacle_error};
use crate::volume::Kind;
use crate::volume::tests::{NAME, World};

impl Changing for World {
    fn table(&mut self) -> &mut Files {
        &mut self.table
    }

    fn elevated(&self) -> bool {
        false
    }

    fn clock(&mut self) -> u64 {
        1
    }

    fn apply(&mut self, _: &HostPath, _: Change) -> Result<(), StorageError> {
        self.storage
    }

    fn probe(&mut self, _: &HostPath) -> Result<(), StorageError> {
        self.storage
    }

    fn created(&mut self, _: &FoldedPath, _: Kind) -> Result<(), Halt> {
        Ok(())
    }

    fn gone(&mut self, _: &FoldedPath, _: Kind) -> Result<(), Halt> {
        Ok(())
    }

    fn unmapped(&mut self, _: &FoldedPath) {}

    fn enter(&mut self, path: HostPath) {
        self.current = path;
    }
}

fn path(parts: &[&str]) -> HostPath {
    HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect())
}

fn world() -> World {
    World::new("name", Ok(Kind::File))
}

const fn failed(error: WinError) -> Result<Answer, Halt> {
    Ok(Answer::fail(error, 0))
}

type Named = fn(&mut dyn Changing, (Va,)) -> Result<Answer, Halt>;

proptest! {
    #[test]
    fn nothing_is_refused_without_a_dacl(name in "[a-z]{1,8}", elevated in any::<bool>()) {
        let files = Files::default();
        for doing in [Doing::PutFile, Doing::MakeFolder, Doing::Read] {
            prop_assert!(permits(&files, elevated, &path(&[&name]).folded(), doing));
        }
    }

    #[test]
    fn long_paths_are_refused_at_248_units(length in 1_usize..300) {
        // `C:` と区切り一つで 3 単位。
        prop_assert_eq!(too_long_to_create(&path(&[&"a".repeat(length)])), length >= 245);
    }

    #[test]
    fn a_null_security_is_plain(_unused in any::<bool>()) {
        let mut world = world();
        prop_assert_eq!(plain_security(world.guest(), SecurityIn::narrow(Va::new(0))), Ok(()));
    }

    #[test]
    fn the_rows_change_the_name(wide in any::<bool>()) {
        // 名前は UTF-16 で置いてあるので、A 版は先頭の 1 文字だけの名前として読む。
        let rows: [Named; 2] = if wide { [delete_file_w, remove_directory_w] } else { [delete_file_a, remove_directory_a] };
        for row in rows {
            prop_assert_eq!(row(&mut world(), (Va::new(NAME),)), Ok(Answer::new(1)));
        }
        let made = if wide { create_directory_w } else { create_directory_a };
        prop_assert_eq!(made(&mut world(), (Va::new(NAME), SecurityIn::narrow(Va::new(0)))), Ok(Answer::new(1)));
    }

    #[test]
    fn a_name_is_read_before_the_change(removing in any::<bool>()) {
        let change = if removing { Change::RemoveFile } else { Change::CreateDirectory };
        prop_assert_eq!(change_name(&mut world(), Va::new(NAME), Chars::Wide, change), Ok(Answer::new(1)));
    }

    #[test]
    fn storage_errors_become_the_last_error(missing in any::<bool>()) {
        let mut world = world();
        let (error, expected) = if missing { (StorageError::NotFound, WinError::FILE_NOT_FOUND) } else { (StorageError::PathNotFound, WinError::PATH_NOT_FOUND) };
        world.storage = Err(error);
        for change in [Change::CreateDirectory, Change::RemoveDirectory, Change::RemoveFile] {
            prop_assert_eq!(change_path(&mut world, &path(&["x"]), change), failed(expected));
        }
    }

    #[test]
    fn the_current_directory_moves_only_to_a_directory(name in "d[a-z]{0,7}") {
        let mut world = world();
        world.storage = Err(StorageError::IsDirectory);
        prop_assert_eq!(move_to(&mut world, path(&[&name])), Ok(Answer::new(1)));
        prop_assert_eq!(world.current_dir(), &path(&[&name]));
        world.storage = Ok(());
        prop_assert_eq!(move_to(&mut world, path(&["file"])), failed(WinError::DIRECTORY));
        prop_assert_eq!(world.current_dir(), &path(&[&name]));
    }

    #[test]
    fn both_widths_move_the_current_directory(wide in any::<bool>()) {
        let mut world = world();
        world.storage = Err(StorageError::IsDirectory);
        let row: Named = if wide { set_current_directory_w } else { set_current_directory_a };
        prop_assert_eq!(row(&mut world, (Va::new(NAME),)), Ok(Answer::new(1)));
    }

    #[test]
    fn a_removed_file_forgets_its_name(number in any::<u64>()) {
        let mut world = world();
        let folded = path(&["gone"]).folded();
        let opening = Opening { access: Access::DELETE, share: Share::ALL, vanishes: false };
        world.table.insert(FileToken(number), folded.clone(), opening, 0);
        prop_assert_eq!(file_removed(&mut world, &folded, 1), Ok(()));
    }

    #[test]
    fn an_obstacle_names_its_error(sharing in any::<bool>()) {
        let (obstacle, error) = if sharing { (Obstacle::Sharing, WinError::SHARING_VIOLATION) } else { (Obstacle::Vanishing, WinError::ACCESS_DENIED) };
        prop_assert_eq!(obstacle_error(obstacle), error);
    }
}
