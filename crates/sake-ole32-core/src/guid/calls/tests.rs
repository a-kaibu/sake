use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation as _, Step};

use super::{AllocatedText, S_OK, iid_from_string, is_equal_guid, string_from_guid2};
use crate::guid::text_bytes;

const ID: u32 = 0x100;
const OTHER: u32 = 0x120;
const TEXT: u32 = 0x200;
const BACK: u32 = 0x300;
const OUT: u32 = 0x320;
const BLOCK: u32 = 0x400;

fn memory(id: [u8; 16], other: [u8; 16]) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (0x100..0x500).map(|at| (at, 0xCC)).collect();
    for (at, byte) in (ID..).zip(id).chain((OTHER..).zip(other)) {
        memory.insert(at, byte);
    }
    memory
}

fn read(memory: &mut BTreeMap<u32, u8>, at: u32, len: usize) -> Vec<u8> {
    Guest::sole(memory).read_vec(Va::new(at), len).unwrap()
}

proptest! {
    /// 文字列にして読み戻すと同じ GUID で、大きさが足りなければ何も書かない。
    #[test]
    fn text_round_trips(id in any::<[u8; 16]>(), capacity in -2..45_i32) {
        let mut memory = memory(id, id);
        let written = string_from_guid2(Guest::sole(&mut memory), (Va::new(ID), Va::new(TEXT), DataLength(capacity.cast_unsigned()))).unwrap();
        if capacity < 39 {
            prop_assert_eq!(written, Answer::new(0));
            prop_assert_eq!(read(&mut memory, TEXT, 4), vec![0xCC; 4]);
            return Ok(());
        }
        prop_assert_eq!(written, Answer::new(39));
        prop_assert_eq!(iid_from_string(Guest::sole(&mut memory), (Va::new(TEXT), Va::new(BACK))).unwrap(), Answer::new(S_OK));
        prop_assert_eq!(read(&mut memory, BACK, 16), id.to_vec());
    }

    /// 等しいのは 16 バイトの全てが同じときだけ。
    #[test]
    fn equality_is_of_bytes(id in any::<[u8; 16]>(), other in any::<[u8; 16]>(), same in any::<bool>()) {
        let other = if same { id } else { other };
        let mut memory = memory(id, other);
        let answer = is_equal_guid(Guest::sole(&mut memory), (Va::new(ID), Va::new(OTHER))).unwrap();
        prop_assert_eq!(answer.value, u32::from(id == other));
    }

    /// 取ったブロックに文字列を置き、その番地を書く。
    #[test]
    fn allocated_text_goes_to_the_block(id in any::<[u8; 16]>(), null in any::<bool>()) {
        let mut memory = memory(id, id);
        let out = WordOut::narrow(Va::new(if null { 0 } else { OUT }));
        let Ok(Step::Ask(asked, next)) = AllocatedText::start(Guest::sole(&mut memory), (Va::new(ID), out)) else { panic!("頼まない") };
        prop_assert_eq!(asked.0, vec![78]);
        let done = AllocatedText::resume(Guest::sole(&mut memory), next, Some(vec![BLOCK]));
        if null {
            prop_assert!(matches!(done, Err(Halt::Refused(_))));
        } else {
            prop_assert_eq!(done, Ok(Step::Done(Answer::new(S_OK))));
            prop_assert_eq!(read(&mut memory, BLOCK, 78), text_bytes(&id));
            prop_assert_eq!(read(&mut memory, OUT, 4), BLOCK.to_le_bytes().to_vec());
        }
    }
}
