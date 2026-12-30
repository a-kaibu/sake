//! 文脈を通さない読み書きの性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::object::testing::{OUT, THIS, a_buffer, a_device, table};

/// 資源の面。
const RESOURCE: u32 = 0x1100;

proptest! {
    #[test]
    fn only_an_opened_subresource_is_stored(sub in 0u32..3) {
        let mut objects = table(a_device());
        a_buffer(&mut objects, RESOURCE, 0);
        let mut memory = (OUT..OUT.saturating_add(0x100)).map(|at| (at, 1)).collect::<BTreeMap<u32, u8>>();
        let state = Storing { objects: &mut objects, guest: Guest::sole(&mut memory) };
        let args = (ComObject(THIS), ComObject(RESOURCE), Index(sub), Va::new(0), Va::new(OUT), DataLength(256), DataLength(256));
        prop_assert_eq!(write_to_subresource(state, args), Err(Halt::Refused(D3d11CoreCase::SubresourceClosed.into())));
        let state = Storing { objects: &mut objects, guest: Guest::sole(&mut memory) };
        let args = (ComObject(THIS), Va::new(OUT), DataLength(256), DataLength(256), ComObject(RESOURCE), Index(sub), Va::new(0));
        prop_assert!(read_from_subresource(state, args).is_err());
    }
}
