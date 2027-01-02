//! 道筋の先を調べる処理の性質。

use sake_winapi::encoding::Encoding;
use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer as Reply, Operation, Step};

use super::{LookOp, Looking, PathFileExistsW, PathIsDirectoryW, Probe};
use crate::testing::{place, process};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn the_attributes_decide_the_answer(bits in any::<u32>()) {
        let mut memory = BTreeMap::new();
        place(&mut memory, Va::new(0x1000), &[0x61, 0, 0, 0]);
        let asked = LookOp::<PathIsDirectoryW>::start(Guest::new(&mut memory, process()), (Va::new(0x1000),));
        prop_assert_eq!(asked, Ok(Step::Ask(Probe { api: "PathIsDirectoryW", name: 0x1000, text: Encoding::Wide }, Looking)));
        let directory = LookOp::<PathIsDirectoryW>::resume(Guest::new(&mut memory, process()), Looking, Ok(bits));
        prop_assert_eq!(directory, Ok(Step::Done(Reply::new(bits & 0x10))));
        let exists = LookOp::<PathFileExistsW>::resume(Guest::new(&mut memory, process()), Looking, Ok(bits));
        prop_assert_eq!(exists, Ok(Step::Done(Reply::new(1))));
        let missing = LookOp::<PathFileExistsW>::resume(Guest::new(&mut memory, process()), Looking, Err(WinError::FILE_NOT_FOUND));
        prop_assert_eq!(missing, Ok(Step::Done(Reply::fail(WinError::FILE_NOT_FOUND, 0))));
    }
}
