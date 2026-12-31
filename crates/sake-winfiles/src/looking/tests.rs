//! 名前を調べる処理の性質。Windows との照合は guest/attrex.c・guest/tmpattr.c・guest/widefiles.c の縦断試験。

use proptest::prelude::*;
use sake_kernel32_core::files::attributes::{Attributes, Marks};
use sake_winapi::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Looking, attribute_bits, get_file_attributes_a, get_file_attributes_w, look};
use crate::marking::Marking;
use crate::searching::sole::{SoleTree, path};
use crate::volume::Kind;
use crate::volume::tests::{NAME, World};

impl Looking for World {
    fn pipe_attributes(&mut self, _: Va, _: Encoding) -> Result<Option<Result<u32, WinError>>, Halt> {
        Ok(None)
    }
}

proptest! {
    #[test]
    fn the_bits_tell_a_folder_from_a_file(name in "f[a-z]{1,7}", bits in any::<u32>()) {
        let mut tree = SoleTree::new(BTreeMap::new());
        let place = path(&[&name]);
        prop_assert_eq!(attribute_bits(&mut tree, &place, Kind::File), 0x20);
        prop_assert_eq!(attribute_bits(&mut tree, &place, Kind::Directory), 0x10);
        let marks = Attributes::created(bits);
        tree.keep(place.folded(), Marks::File(marks));
        prop_assert_eq!(attribute_bits(&mut tree, &place, Kind::File), marks.file_bits());
        tree.keep(place.folded(), Marks::Directory(marks));
        prop_assert_eq!(attribute_bits(&mut tree, &place, Kind::Directory), marks.directory_bits());
    }

    #[test]
    fn a_name_that_is_there_has_its_kind(wide in any::<bool>(), directory in any::<bool>()) {
        let kind = if directory { Kind::Directory } else { Kind::File };
        let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
        let seen = look(&mut World::new("name", Ok(kind)), Va::new(NAME), chars).map(|found| found.map(|seen| seen.kind));
        prop_assert_eq!(seen, Ok(Ok(kind)));
    }

    #[test]
    fn a_missing_name_answers_with_its_error(wide in any::<bool>(), path in any::<bool>()) {
        let error = if path { WinError::PATH_NOT_FOUND } else { WinError::FILE_NOT_FOUND };
        let row = if wide { get_file_attributes_w } else { get_file_attributes_a };
        prop_assert_eq!(row(&mut World::new("name", Err(error)), (Va::new(NAME),)), Ok(Answer::fail(error, u32::MAX)));
    }
}
