use proptest::prelude::*;
use sake_host::FoldedPath;
use sake_kernel32_core::sync::EndKey;
use sake_num::len64;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Answering, SetEndOfFile, Truncate, Truncating, truncate};
use crate::rework::sole::{FILE, SoleFile};
use crate::seek::Seeking;

impl Truncating for SoleFile {
    fn pipe_writable(&self, _: EndKey) -> Result<bool, Halt> {
        Ok(false)
    }

    fn mapped_size(&self, _: &FoldedPath) -> Option<u32> {
        self.mapped.then_some(16)
    }
}

proptest! {
    /// 写像が無ければ、今の位置を新しい長さにする要求を出す。
    #[test]
    fn asks_for_the_position(content in proptest::collection::vec(any::<u8>(), 0..64), position in 0_u64..128) {
        let mut sole = SoleFile::new(content);
        let key = sole.key;
        sole.files.seek(key, position);
        let asked = Truncate { file: key, len: position, answering: Answering::Flag };
        prop_assert_eq!(SetEndOfFile::start(&mut sole, (FILE,)), Ok(Step::Ask(asked, ())));
    }

    /// 大きさ 16 の写像が残れば、それより短くする要求は断り、今の長さ以上なら出す。
    #[test]
    fn keeps_the_mapped_part(size in 32_usize..64, position in 0_u64..128) {
        let mut sole = SoleFile::new(vec![0; size]);
        sole.mapped = true;
        let key = sole.key;
        sole.files.seek(key, position);
        let answer = truncate(&mut sole, FILE, Answering::Returned);
        if position >= len64(size) {
            let asked = Truncate { file: key, len: position, answering: Answering::Returned };
            prop_assert_eq!(answer, Ok(Step::Ask(asked, ())));
        } else if position < 16 {
            let refused = Answer::fail(crate::relocating::rules::USER_MAPPED_FILE, u32::MAX);
            prop_assert_eq!(answer, Ok(Step::Done(refused)));
        } else {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        }
    }

    /// 無いハンドルは断る。
    #[test]
    fn refuses_a_wrong_handle(handle in 8_u32..0x1000) {
        let mut sole = SoleFile::new(Vec::new());
        prop_assert_eq!(sole.object(Handle(handle)), None);
        let refused = Answer::fail(WinError::INVALID_HANDLE, 0);
        prop_assert_eq!(truncate(&mut sole, Handle(handle), Answering::Flag), Ok(Step::Done(refused)));
    }
}
