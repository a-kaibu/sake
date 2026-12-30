//! 資源の中身の読み書きの性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::draw::Span;
use crate::object::testing::{THIS, a_buffer, a_device, table};

/// 資源の面。
const RESOURCE: u32 = 0x1100;

proptest! {
    #[test]
    fn written_bytes_are_read_back(offset in 0u32..250, byte in any::<u8>()) {
        let mut objects = table(a_device());
        let id = a_buffer(&mut objects, RESOURCE, 0);
        let mut memory = BTreeMap::new();
        let mut guest = Guest::sole(&mut memory);
        prop_assert_eq!(write(&mut objects, &mut guest, id, offset, &[byte; 4]), Ok(()));
        prop_assert_eq!(read(&mut objects, &mut guest, id, Span { offset, len: 4 }), Ok(vec![byte; 4]));
        let kept = whole(&objects, &mut guest, id).expect("全体");
        prop_assert_eq!(kept.bytes().get(usize::try_from(offset).expect("位置")).copied(), Some(byte));
        let part = resource_of(&objects, id).expect("資源").part(0).expect("番");
        let region = ([offset, 0, 0], [4, 1, 1]);
        prop_assert_eq!(scatter(&mut objects, &mut guest, id, part, region, &[byte; 4]), Ok(()));
        prop_assert_eq!(extract(&mut objects, &mut guest, id, part, region), Ok(vec![byte; 4]));
        let past = read(&mut objects, &mut guest, id, Span { offset: 254, len: 4 });
        prop_assert!(past.is_err());
        prop_assert!(THIS != RESOURCE);
    }
}
