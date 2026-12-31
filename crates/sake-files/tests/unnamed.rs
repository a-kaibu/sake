//! 名前の無いファイル (`O_TMPFILE`) は、名前を付けるまでどこにも無く、付けられるのは初めの一度だけ。

mod common;

#[cfg(test)]
mod unnamed {
    use proptest::prelude::*;
    use sake_files::{Access, Create, Failure, LastLink, Open, Path, Refusal, Status, Tmpfile};

    use crate::common::files;

    fn how() -> Open {
        Open { access: Access::ReadWrite, status: Status::NONE, create: Create::No, link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 }
    }

    proptest! {
        #[test]
        fn a_file_without_a_name_can_be_named_once(mode in 0..0o1000_u16, adoptable in any::<bool>(), data in prop::collection::vec(any::<u8>(), 0..64)) {
            let mut files = files().unwrap();
            files.make_directory(Path::here(b"/in"), 0o700).unwrap();
            let fd = files.open_unnamed(Path::here(b"/in"), how(), Tmpfile { mode, adoptable }).unwrap();
            files.write(fd, &data).unwrap();
            let gone = Failure::Refused(Refusal::NoEntry);
            prop_assert_eq!(files.stat(Path::here(b"/in/kept"), false).map(|_| ()), Err(gone));
            let named = files.link_open(fd, Path::here(b"/in/kept"));
            prop_assert_eq!(named, if adoptable { Ok(()) } else { Err(gone) });
            if adoptable {
                let shown = files.stat(Path::here(b"/in/kept"), false).unwrap();
                prop_assert_eq!(usize::try_from(shown.size).ok(), Some(data.len()));
                files.unlink(Path::here(b"/in/kept")).unwrap();
                prop_assert_eq!(files.link_open(fd, Path::here(b"/in/again")), Err(gone));
            }
            prop_assert_eq!(files.close(fd), Ok(()));
        }
    }
}
