//! 済んだパイプの呼び出しの答えを書くものの性質。

use proptest::prelude::*;
use sake_core::end::Broken;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::*;
use crate::notice::tests::Fake;
use crate::status::Status;

impl Answering for Fake {
    fn told(&self, end: EndKey, _: Mode, _: Asked) -> Result<[(u32, u32); 4], Broken> {
        Ok([(0x1100, u32::from(end != EndKey::new(0)).wrapping_mul(5)), (0x1104, 2), (0, 3), (0, 4)])
    }
}

proptest! {
    /// 読んだ分と数は書いて TRUE、読み残しは ERROR_MORE_DATA、断りは何も書かない。書けないバッファは数の後で誤り。
    #[test]
    fn a_finished_call_writes_its_answer(data in prop::collection::vec(any::<u8>(), 0..8), more in any::<bool>(), bad in any::<bool>(), left in proptest::option::of(0usize..9)) {
        let mut fake = Fake::new(Word::Narrow);
        let buffer = if bad { Va::new(0x10) } else { Va::new(0x1200) };
        let count = Va::new(0x1100);
        let notice = Some(Notice { base: Va::new(0x1300), event: None, silent: false });
        let read = answer(&mut fake, Done::Read(data.clone(), more), Outs::Read { buffer, count }, notice).unwrap();
        let len = u32::try_from(data.len()).unwrap();
        prop_assert_eq!(fake.bytes(0x1100, 4), len.to_le_bytes());
        let failed = bad && !data.is_empty();
        prop_assert_eq!(read.value, u32::from(!failed && !more));
        if !failed {
            prop_assert_eq!(fake.bytes(0x1200, data.len()), data.clone());
        }
        let wrote = answer(&mut fake, Done::Wrote(data.len()), Outs::Write { count }, None).unwrap();
        prop_assert_eq!(wrote.value, 1);
        let peeked = Done::Peeked { bytes: data.clone(), held: data.len(), left };
        prop_assert!(answer(&mut fake, peeked, Outs::Peek([0, 0x1100, 0x1104, 0x1108]), None).is_ok());
        prop_assert_eq!(fake.bytes(0x1104, 4), len.to_le_bytes());
        let looked = Outs::Asked { end: EndKey::new(5), at: Asked::State([0, 0]) };
        prop_assert!(answer(&mut fake, Done::Looked(Mode::default()), looked, None).is_ok());
        prop_assert_eq!(fake.bytes(0x1100, 4), 5u32.to_le_bytes());
        let refused = answer(&mut fake, Done::Refused(Status::Cancelled), Outs::Nothing, None).unwrap();
        prop_assert_eq!(refused.error, Status::Cancelled.error());
        prop_assert_eq!(answer(&mut fake, Done::Fine, Outs::Nothing, None).unwrap().value, 1);
        let mismatched = answer(&mut fake, Done::Fine, Outs::Write { count }, None);
        prop_assert!(matches!(mismatched, Err(Halt::Broken(_))));
    }
}
