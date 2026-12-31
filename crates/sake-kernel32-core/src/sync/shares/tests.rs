//! 共有の資源の名前の性質。

use proptest::prelude::*;

use super::{Publication, Published, named, publish};
use crate::handles::Handles;
use crate::sync::{Closed, ObjectName, Objects, Shared};

proptest! {
    /// 名前のある物は、大文字と小文字の違う名前を塞ぎ、どちらの名前でも引け、最後のハンドルで消える。
    #[test]
    fn a_shared_name_blocks_every_case(text in "[a-z]{1,12}", global in any::<bool>(), access in any::<u32>()) {
        let (mut handles, mut objects) = (Handles::default(), Objects::default());
        let name = |text: &str| ObjectName { global, text: text.encode_utf16().collect() };
        let asked = |text: &str| Publication { name: Some(name(text)), access, inherited: false };
        let Ok(Published::Made(_, key)) = publish(&mut handles, &mut objects, asked(&text)) else { return Err(TestCaseError::fail("作れない")) };
        let upper = text.to_ascii_uppercase();
        prop_assert_eq!(publish(&mut handles, &mut objects, asked(&upper)), Ok(Published::Exists));
        prop_assert_eq!(named(&objects, &name(&upper)), Some(key));
        prop_assert!(objects.holds(Shared::Resource(key)));
        prop_assert_eq!(objects.closed(Shared::Resource(key)), Ok(Closed::Last));
        prop_assert_eq!(named(&objects, &name(&text)), None);
        prop_assert!(!objects.holds(Shared::Resource(key)));
    }
}
