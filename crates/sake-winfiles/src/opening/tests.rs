//! 開く処理の決まりの性質。開いた答えと Windows 実機との照合は guest/sysmisc.c の hint.*・guest/devopen.c・guest/widefiles.c の
//! 縦断試験。

use proptest::prelude::*;
use sake_host::{Create, FileToken, FoldedPath, HostPath, OpenHow, Opened, StorageError};
use sake_kernel32_core::files::chars::Chars;
use sake_kernel32_core::pipe::naming::open::PipeOpen;
use sake_winapi::args::{AccessMask, Flags, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::{Answer, Halt};

use super::create::{create_file, create_file_2, create_file_a, create_file_w};
use super::rules::{disposition, open_error, refuses, sharing};
use super::{Creating, Entering};
use crate::files::{FileKey, Files, Opening};
use crate::volume::tests::{NAME, World, path};
use crate::volume::Kind;

impl Creating for World {
    fn open_pipe(&mut self, _: Chars, _: PipeOpen) -> Result<Option<Answer>, Halt> {
        Ok(None)
    }

    fn open_stored(&mut self, _: &HostPath, _: OpenHow) -> Result<Opened, StorageError> {
        self.storage.map(|()| Opened { file: FileToken(1), existed: true, len: 5, linked: false })
    }

    fn met_link(&mut self, _: &FoldedPath, _: u64) {}

    fn register(&mut self, Entering { file, len }: Entering, path: FoldedPath, opening: Opening) -> Result<(Handle, FileKey), Halt> {
        Ok((Handle(8), self.table.insert(file, path, opening, len)))
    }

    fn directory_handle(&mut self, _: FoldedPath, _: Opening) -> Result<Handle, Halt> {
        Ok(Handle(12))
    }

    fn made_overlapped(&mut self, _: FileKey) -> Result<(), Halt> {
        Ok(())
    }

    fn inherit(&mut self, _: Handle, _: bool) {}
}

fn world() -> World {
    World::new("name", Ok(Kind::File))
}

const fn args(how: u32) -> super::create::CreateArgs {
    (Va::new(NAME), AccessMask(0x8000_0000), Flags(1), SecurityIn::narrow(Va::new(0)), Number(how), Flags(0x80), Handle(0))
}

proptest! {
    #[test]
    fn every_disposition_has_one_meaning(value in 0_u32..16) {
        let expected = match value {
            1 => Some((Create::New, false)),
            2 => Some((Create::IfMissing, true)),
            3 => Some((Create::Never, false)),
            4 => Some((Create::IfMissing, false)),
            5 => Some((Create::Never, true)),
            _ => None,
        };
        prop_assert_eq!(disposition(value), expected);
    }

    #[test]
    fn sharing_takes_only_the_share_bits(bits in any::<u32>()) {
        let share = sharing(bits);
        prop_assert_eq!(share.is_some(), bits < 8);
        if let Some(share) = share {
            prop_assert_eq!((share.read, share.write, share.delete), (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0));
        }
    }

    #[test]
    fn missing_and_taken_names_have_errors(missing in any::<bool>()) {
        let error = if missing { StorageError::NotFound } else { StorageError::Failed };
        prop_assert_eq!(open_error(error).is_some(), missing);
    }

    #[test]
    fn an_existing_file_opens_with_its_last_error(wide in any::<bool>(), always in any::<bool>()) {
        let how = if always { 4 } else { 3 };
        let row = if wide { create_file_w } else { create_file_a };
        let error = if always { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
        prop_assert_eq!(row(&mut world(), args(how)), Ok(Answer { error: Some(error), ..Answer::new(8) }));
    }

    #[test]
    fn a_bad_disposition_is_a_bad_parameter(how in 6_u32..100) {
        prop_assert_eq!(create_file(&mut world(), Chars::Wide, args(how)), Ok(Answer::fail(WinError::INVALID_PARAMETER, u32::MAX)));
    }

    #[test]
    fn create_file_2_takes_no_extended_parameters(missing in any::<bool>()) {
        let mut world = world();
        world.storage = if missing { Err(StorageError::NotFound) } else { Ok(()) };
        let expected = if missing { Answer::fail(WinError::FILE_NOT_FOUND, u32::MAX) } else { Answer { error: Some(WinError::SUCCESS), ..Answer::new(8) } };
        let row = (Va::new(NAME), AccessMask(0x8000_0000), Flags(1), Number(3), Va::new(0));
        prop_assert_eq!(create_file_2(&mut world, row), Ok(expected));
    }

    #[test]
    fn a_file_without_a_dacl_is_never_denied(name in "d[a-z]{0,7}", elevated in any::<bool>(), desired in any::<u32>()) {
        let opened = sake_advapi32_core::inherit::Opened { desired, vanishes: false, truncates: false };
        prop_assert_eq!(refuses(&Files::default(), elevated, &path(&[&name]).folded(), None, opened), Some(false));
    }
}
