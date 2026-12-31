//! 割り当て器の関数を、任意の順の呼び出しで模型のヒープと比べる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::{ComObject, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ByteSize, WordOut};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::imalloc::{Alloc, DidAlloc, Free, GetSize, Realloc, heap_minimize, malloc_ref};
use super::{CoGet, GetMalloc, CoTaskMemAlloc, CoTaskMemFree, CoTaskMemRealloc, Waiting};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Made;

impl Ask for Made {
    type Reply = u32;
}

/// 覚えた IMalloc。
const MALLOC: u32 = 0x40;
/// これ以上の大きさは取れない。
const HUGE: u32 = 1000;

/// 模型のヒープ。
#[derive(Default)]
struct Model {
    blocks: BTreeMap<u32, u32>,
    made: u32,
}

impl Model {
    fn take(&mut self, size: u32) -> Option<u32> {
        if size >= HUGE {
            return None;
        }
        self.made = self.made.wrapping_add(1);
        let block = self.made.wrapping_mul(0x1000);
        self.blocks.insert(block, size);
        Some(block)
    }

    fn answer(&mut self, ask: Heap) -> Heaped {
        match ask {
            Heap::Take(size) => Heaped::Block(self.take(size)),
            Heap::Free(block) => Heaped::Freed(self.blocks.remove(&block).is_some()),
            Heap::Size(block) => Heaped::Size(self.blocks.get(&block).copied()),
            Heap::Resize { block, size } => {
                if !self.blocks.contains_key(&block) {
                    Heaped::Foreign
                } else if let Some(moved) = self.take(size) {
                    self.blocks.remove(&block);
                    Heaped::Block(Some(moved))
                } else {
                    Heaped::Block(None)
                }
            }
        }
    }

    fn run<O>(&mut self, state: fn() -> O::State<'static>, args: O::Args) -> Result<Answer, Halt>
    where
        O: Operation<Ask = Heap, Next = Waiting>,
    {
        match O::start(state(), args)? {
            Step::Done(answer) => Ok(answer),
            Step::Ask(ask, next) => {
                let reply = self.answer(ask);
                match O::resume(state(), next, reply)? {
                    Step::Done(answer) => Ok(answer),
                    Step::Ask(..) => panic!("二度頼んだ"),
                }
            }
        }
    }
}

/// 呼び出し。番地はこれまでに渡した番地の何番目か (無ければ NULL)。
#[derive(Clone, Copy, Debug)]
enum Call {
    Alloc(u32),
    Free(u8),
    Realloc(u8, u32),
    GetSize(u8),
    DidAlloc(u8),
}

fn call() -> impl Strategy<Value = Call> {
    let size = prop_oneof![0..8_u32, Just(HUGE)];
    prop_oneof![
        size.clone().prop_map(Call::Alloc),
        any::<u8>().prop_map(Call::Free),
        (any::<u8>(), size).prop_map(|(at, size)| Call::Realloc(at, size)),
        any::<u8>().prop_map(Call::GetSize),
        any::<u8>().prop_map(Call::DidAlloc),
    ]
}

fn given(seen: &[u32], at: u8) -> u32 {
    let index = usize::from(at).checked_rem(seen.len().saturating_add(1)).unwrap_or_default();
    seen.get(index).copied().unwrap_or(0)
}

const fn made() -> Option<u32> {
    Some(MALLOC)
}

const fn unit() {}

const NO_MEMORY: Answer = Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0);

proptest! {
    /// CoTaskMem と IMalloc は同じヒープを使い、返したブロックは二度と返せない。
    #[test]
    fn both_faces_share_one_heap(calls in prop::collection::vec((call(), any::<bool>()), 0..24)) {
        let mut model = Model::default();
        let mut seen = Vec::new();
        let this = ComObject(MALLOC);
        for (call, imalloc) in calls {
            let held = model.blocks.clone();
            match call {
                Call::Alloc(size) => {
                    let answer = if imalloc { model.run::<Alloc>(made, (this, ByteSize(size))) } else { model.run::<CoTaskMemAlloc>(unit, (ByteSize(size),)) }.unwrap();
                    if size >= HUGE {
                        prop_assert_eq!(answer, NO_MEMORY);
                    } else {
                        prop_assert_eq!(model.blocks.get(&answer.value), Some(&size));
                        seen.push(answer.value);
                    }
                }
                Call::Free(at) => {
                    let block = given(&seen, at);
                    let answer = if imalloc { model.run::<Free>(made, (this, Va::new(block))) } else { model.run::<CoTaskMemFree>(unit, (Va::new(block),)) };
                    if block == 0 || held.contains_key(&block) {
                        prop_assert_eq!(answer, Ok(Answer::new(0)));
                        prop_assert!(!model.blocks.contains_key(&block));
                    } else {
                        prop_assert!(matches!(answer, Err(Halt::Refused(_))));
                    }
                }
                Call::Realloc(at, size) => {
                    let block = given(&seen, at);
                    let answer = if imalloc { model.run::<Realloc>(made, (this, Va::new(block), ByteSize(size))) } else { model.run::<CoTaskMemRealloc>(unit, (Va::new(block), ByteSize(size))) };
                    if block != 0 && !held.contains_key(&block) {
                        prop_assert!(matches!(answer, Err(Halt::Refused(_))));
                    } else if block != 0 && size == 0 {
                        prop_assert_eq!(answer, Ok(Answer::new(0)));
                        prop_assert!(!model.blocks.contains_key(&block));
                    } else if size >= HUGE {
                        prop_assert_eq!(answer, Ok(NO_MEMORY));
                        prop_assert_eq!(&model.blocks, &held);
                    } else {
                        let moved = answer.unwrap().value;
                        prop_assert_eq!(model.blocks.get(&moved), Some(&size));
                        seen.push(moved);
                    }
                }
                Call::GetSize(at) => {
                    let block = given(&seen, at);
                    let answer = model.run::<GetSize>(made, (this, Va::new(block)));
                    match held.get(&block) {
                        Some(&size) => prop_assert_eq!(answer, Ok(Answer::new(size))),
                        None if block == 0 => prop_assert_eq!(answer, Ok(Answer::wide(None, u64::MAX))),
                        None => prop_assert!(matches!(answer, Err(Halt::Refused(_)))),
                    }
                }
                Call::DidAlloc(at) => {
                    let block = given(&seen, at);
                    let answer = model.run::<DidAlloc>(made, (this, Va::new(block))).unwrap();
                    let expected = if block == 0 { u32::MAX } else { u32::from(held.contains_key(&block)) };
                    prop_assert_eq!(answer, Answer::new(expected));
                }
            }
        }
    }

    /// IMalloc の関数は、覚えた番地だけを受ける。
    #[test]
    fn only_the_made_malloc_is_accepted(remembered in prop::option::of(any::<u32>()), this in any::<u32>()) {
        let same = remembered == Some(this);
        prop_assert_eq!(malloc_ref(remembered, (ComObject(this),)).is_ok(), same);
        prop_assert_eq!(heap_minimize(remembered, (ComObject(this),)).is_ok(), same);
    }

    /// CoGetMalloc は MEMCTX_TASK だけを受け、IMalloc の番地を書く。
    #[test]
    fn co_get_malloc_writes_the_one_malloc(context in 0..3_u32, malloc in any::<u32>()) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x104).map(|at| (at, 0)).collect();
        let started = GetMalloc::<Made, CoGet>::start(Guest::sole(&mut memory), (Number(context), WordOut::narrow(Va::new(0x100))));
        if context != 1 {
            prop_assert!(matches!(started, Err(Halt::Refused(_))));
            return Ok(());
        }
        let Ok(Step::Ask(Made, next)) = started else { panic!("頼まない") };
        let done = GetMalloc::<Made, CoGet>::resume(Guest::sole(&mut memory), next, malloc).unwrap();
        prop_assert_eq!(done, Step::Done(Answer::new(0)));
        prop_assert_eq!(Guest::sole(&mut memory).read::<4>(Va::new(0x100)).unwrap(), malloc.to_le_bytes());
    }
}
