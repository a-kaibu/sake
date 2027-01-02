use proptest::prelude::*;

use crate::placed::tests::{OWNER, files};
use crate::{Hosted, Links, Path, Stamp};

fn succeeded<T>(answer: crate::Answer<T>) -> Result<T, TestCaseError> {
    answer.map_err(|failure| TestCaseError::fail(format!("{failure:?}")))
}

proptest! {
    /// 根を替えた後は、どんな名前を引いても根の外のファイルに着かない。根の中のファイルは `/` からの名前で着く。
    #[test]
    fn no_name_leaves_the_root(steps in prop::collection::vec(prop_oneof![Just(".."), Just("."), Just("in"), Just("out"), Just("")], 0..8), absolute in any::<bool>(), allowed in any::<bool>()) {
        let mut files = files();
        succeeded(files.host_put(b"/jail/in", OWNER, Hosted::Folder(Stamp::Now)))?;
        succeeded(files.host_put(b"/jail/in/here", OWNER, Hosted::Program(b"in", Stamp::Now)))?;
        succeeded(files.host_put(b"/jail/out", OWNER, Hosted::Link(b"../../secret", Stamp::Now)))?;
        succeeded(files.host_put(b"/secret", OWNER, Hosted::Program(b"outside", Stamp::Now)))?;
        succeeded(files.enter(Path::here(b"/jail")))?;
        let changed = files.change_root(Path::here(b"/jail"), allowed);
        prop_assert_eq!((changed.is_ok(), files.rooted()), (allowed, allowed));
        if allowed {
            let joined = [steps.join("/").as_str(), "/secret"].concat();
            let name = if absolute { format!("/{joined}") } else { joined.trim_start_matches('/').to_owned() };
            prop_assert!(files.stat(Path::here(name.as_bytes()), Links::Follow).is_err());
            let inside = succeeded(files.stat(Path::here(b"/in/here"), Links::Follow))?;
            prop_assert_eq!(inside.size, 2);
        }
    }
}
