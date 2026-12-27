//! 名前の指す所だけを開いた記述子 (`O_PATH`) が、内容と属性には触れられず、指す所は分かること。

mod common;

#[cfg(test)]
mod path_only {
    use proptest::prelude::*;
    use sake_files::{Access, Create, Failure, LastLink, Open, Ownership, Path, Refusal, Status};

    use crate::common::files;

    fn how() -> Open {
        Open { access: Access::Path, status: Status::NONE, create: Create::No, link: LastLink::Open, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 }
    }

    proptest! {
        #[test]
        fn a_held_link_tells_its_target_and_nothing_else(target in "[a-z/]{1,40}", size in 1..16_usize) {
            let mut files = files().unwrap();
            files.make_link(target.as_bytes(), Path::here(b"/link")).unwrap();
            let fd = files.open(Path::here(b"/link"), how()).unwrap();
            let held = files.link_target_open(fd).unwrap().into_owned();
            prop_assert_eq!(held.as_slice(), target.as_bytes());
            let bad = Failure::Refused(Refusal::BadDescriptor);
            prop_assert_eq!(files.read(fd, &mut vec![0; size]), Err(bad));
            prop_assert_eq!(files.write(fd, &vec![0; size]), Err(bad));
            prop_assert_eq!(files.set_mode_open(fd, 0o600), Err(bad));
            prop_assert_eq!(files.set_owner_open(fd, Ownership { user: None, group: None }), Err(bad));
            prop_assert_eq!(files.opened(fd).map(|_| ()), Err(bad));
            prop_assert_eq!(files.flags_of(fd).map(|opened| opened.access), Ok(Access::Path));
        }

        #[test]
        fn only_the_own_owner_is_kept_through_a_held_file(user in prop_oneof![Just(None), Just(Some(1000_u32)), any::<u32>().prop_map(Some)]) {
            let mut files = files().unwrap();
            files.make_directory(Path::here(b"/held"), 0o700).unwrap();
            let fd = files.open(Path::here(b"/held"), how()).unwrap();
            let changed = files.set_owner_named(fd, Ownership { user, group: None });
            prop_assert_eq!(changed.is_ok(), user.is_none_or(|user| user == 1000));
        }
    }
}
