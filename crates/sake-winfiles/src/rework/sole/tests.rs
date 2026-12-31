//! 模型の性質: 書く・切る・読むが、並べたバイトへの操作と同じ。

use proptest::prelude::*;
use sake_num::len64;

use super::{Act, Rework, SoleFile};

proptest! {
    #[test]
    fn work_on_the_file_is_work_on_its_bytes(before in prop::collection::vec(any::<u8>(), 0..32), written in prop::collection::vec(any::<u8>(), 0..32), len in 0_u32..48) {
        let mut world = SoleFile::new(before.clone());
        let file = world.key;
        prop_assert_eq!(world.perform(Rework { file, act: Act::Write(written.clone()) }), Ok(Vec::new()));
        prop_assert_eq!(world.files.get(file).map(crate::files::OpenFile::position), Some(len64(written.len())));
        let mut expected = written.clone();
        expected.extend(before.iter().skip(written.len()));
        prop_assert_eq!(world.perform(Rework { file, act: Act::Read }), Ok(expected.clone()));
        prop_assert_eq!(world.files.length(file), Some(len64(expected.len())));
        prop_assert_eq!(world.perform(Rework { file, act: Act::Resize(len) }), Ok(Vec::new()));
        expected.resize(usize::try_from(len).unwrap(), 0);
        prop_assert_eq!(&world.content, &expected);
        prop_assert_eq!(world.files.length(file), Some(u64::from(len)));
    }
}
