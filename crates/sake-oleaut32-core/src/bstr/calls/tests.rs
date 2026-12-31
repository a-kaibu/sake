use sake_winapi::portable::WordOut;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::{SysAllocStringByteLen, SysFreeString, SysReAllocStringLen, sys_string_byte_len, sys_string_len};

const PLACE: u32 = 0x40;
const BLOCK: u32 = 0x100;
const TEXT: u32 = 0x200;

fn memory() -> BTreeMap<u32, u8> {
    (0..0x400).map(|at| (at, 0)).collect()
}

/// 頼みを一つ出して済ませた答え。
fn answered<T: Operation<Ask = Heap>>(
    memory: &mut BTreeMap<u32, u8>,
    args: T::Args,
    reply: Heaped,
    state: impl for<'a> Fn(&'a mut BTreeMap<u32, u8>) -> T::State<'a>,
) -> (Option<Heap>, Answer) {
    match T::start(state(memory), args).unwrap() {
        Step::Done(answer) => (None, answer),
        Step::Ask(ask, next) => match T::resume(state(memory), next, reply).unwrap() {
            Step::Done(answer) => (Some(ask), answer),
            Step::Ask(..) => panic!("二度目の頼み"),
        },
    }
}

proptest! {
    /// 取った BSTR の長さと中身は元の通りで、放すとそのブロックを返す。
    #[test]
    fn a_new_string_keeps_its_bytes(contents in prop::collection::vec(any::<u8>(), 0..32)) {
        let mut memory = memory();
        Guest::sole(&mut memory).write(Va::new(TEXT), &contents).unwrap();
        let bytes = u32::try_from(contents.len()).unwrap();
        let args = (Va::new(TEXT), DataLength(bytes));
        let (ask, answer) = answered::<SysAllocStringByteLen>(&mut memory, args, Heaped::Block(Some(BLOCK)), |memory| Guest::sole(memory));
        prop_assert_eq!(ask, bytes.checked_add(6).map(Heap::Take));
        let string = BLOCK.wrapping_add(4);
        prop_assert_eq!(answer.value, string);
        prop_assert_eq!(Guest::sole(&mut memory).read_vec(Va::new(string), contents.len()).unwrap(), contents);
        prop_assert_eq!(sys_string_byte_len(Guest::sole(&mut memory), (Va::new(string),)).unwrap().value, bytes);
        prop_assert_eq!(Some(sys_string_len(Guest::sole(&mut memory), (Va::new(string),)).unwrap().value), bytes.checked_div(2));
        let (ask, _) = answered::<SysFreeString>(&mut memory, (Va::new(string),), Heaped::Freed(true), |memory| Guest::sole(memory));
        prop_assert_eq!(ask, Some(Heap::Free(BLOCK)));
    }

    /// 置き場所が NULL の取り直しは新しく取り、前があれば取り直して、番地を置き場所へ書く。
    #[test]
    fn a_resized_string_is_written_back(length in 0_u32..64, held in any::<bool>()) {
        let mut memory = memory();
        let old = if held { BLOCK.wrapping_add(4) } else { 0 };
        Guest::sole(&mut memory).write(Va::new(PLACE), &old.to_le_bytes()).unwrap();
        let args = (WordOut::narrow(Va::new(PLACE)), Va::new(0), DataLength(length));
        let (ask, answer) = answered::<SysReAllocStringLen>(&mut memory, args, Heaped::Block(Some(BLOCK)), |memory| Guest::sole(memory));
        let size = length.checked_mul(2).and_then(|bytes| bytes.checked_add(6)).unwrap();
        let expected = if held { Heap::Resize { block: BLOCK, size } } else { Heap::Take(size) };
        prop_assert_eq!(ask, Some(expected));
        prop_assert_eq!(answer.value, 1);
        prop_assert_eq!(u32::from_le_bytes(Guest::sole(&mut memory).read::<4>(Va::new(PLACE)).unwrap()), BLOCK.wrapping_add(4));
    }
}
