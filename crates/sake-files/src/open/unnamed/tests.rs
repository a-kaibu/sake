//! 名前の無いファイルは、名前を付けるまでどこにも無く、付けられるのは初めの一度だけ。

use crate::Links;
use proptest::prelude::*;

use super::Tmpfile;
use crate::tests::{files, read_write};
use crate::{Failure, Path, Refusal};

proptest! {
    #[test]
    fn a_file_without_a_name_can_be_named_once(mode in 0..0o1000_u16, adoptable in any::<bool>(), data in prop::collection::vec(any::<u8>(), 0..64)) {
        let mut files = files();
        files.make_directory(Path::here(b"/in"), 0o700).unwrap();
        let fd = files.open_unnamed(Path::here(b"/in"), read_write(), Tmpfile { mode, adoptable }).unwrap();
        files.write(fd, &data).unwrap();
        let gone = Failure::Refused(Refusal::NoEntry);
        prop_assert_eq!(files.stat(Path::here(b"/in/kept"), Links::Keep).map(|_| ()), Err(gone));
        let named = files.link_open(fd, Path::here(b"/in/kept"));
        prop_assert_eq!(named, if adoptable { Ok(()) } else { Err(gone) });
        if adoptable {
            let shown = files.stat(Path::here(b"/in/kept"), Links::Keep).unwrap();
            prop_assert_eq!(usize::try_from(shown.size).ok(), Some(data.len()));
            files.unlink(Path::here(b"/in/kept")).unwrap();
            prop_assert_eq!(files.link_open(fd, Path::here(b"/in/again")), Err(gone));
        }
        prop_assert_eq!(files.close(fd), Ok(()));
    }
}
