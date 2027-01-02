use proptest::prelude::*;
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::{Flags, Handle};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::Word;

use super::*;
use crate::symbols::Sessions;

/// モジュールを一つも持たない表。
struct NoImages;

impl Images for NoImages {
    fn base_at(&self, _at: u32) -> Option<u32> {
        None
    }
}

/// `NoImages` を借りる StackWalk64。
struct Bare;

impl Host for Bare {
    type Images<'a> = NoImages;
}

/// アプリの読み取りの関数の番地。
const READER: u32 = 0x1234;
const ME: Handle = Handle(0xFFFF_FFFF);
/// 使うメモリの大きさ。
const SIZE: u32 = 0x1000;
/// STACKFRAME64 と CONTEXT の置き場。
const FRAME: u32 = 0;
const CONTEXT_AT: u32 = 0x400;
/// 鎖を置く所。
const STACK: u32 = 0x900;

struct Process {
    sessions: Sessions,
    heap: SoleHeap,
    base: u32,
    word: Word,
}

impl Process {
    fn new(word: Word) -> Self {
        let mut heap = SoleHeap::new();
        let base = heap.take(SIZE, true).unwrap().unwrap();
        Self { sessions: Sessions::default(), heap, base, word }
    }

    fn at(&self, offset: u32) -> Va {
        Va::new(self.base.wrapping_add(offset))
    }

    fn put(&mut self, offset: u32, words: &[u32]) {
        let at = self.at(offset);
        self.heap.guest().write_words(at, words).unwrap();
    }

    fn state(&mut self) -> Walking<'_, NoImages> {
        Walking { sessions: &self.sessions, images: NoImages, guest: self.heap.guest(), word: self.word }
    }

    /// AddrPC・AddrFrame・AddrStack だけを持つ初めのフレーム。
    fn first(&mut self, pc: u32, frame: u32, stack: u32) {
        self.put(FRAME, &[0; 32]);
        for (offset, value) in [(0, pc), (32, frame), (48, stack)] {
            self.put(offset, &[value, 0, 0, 3]);
        }
    }

    /// StackWalk64 を呼び、読み取りの関数の呼び出しにはメモリから答える。戻り値と、呼んだ回数。
    fn walk(&mut self, read: u32) -> (u32, usize) {
        let machine = match self.word {
            Word::Narrow => 0x14C,
            Word::Wide => 0x8664,
        };
        let context = self.at(CONTEXT_AT);
        let args = (Flags(machine), ME, ME, self.at(FRAME), context, Va::new(read), Va::new(0), Va::new(0), Va::new(0));
        let mut step = StackWalk64::<Bare>::start(self.state(), args).unwrap();
        let mut calls = 0_usize;
        loop {
            match step {
                Step::Done(answer) => return (answer.value, calls),
                Step::Ask(call, next) => {
                    calls = usize::wrapping_add(calls, 1);
                    let reply = self.answer(&call);
                    step = StackWalk64::<Bare>::resume(self.state(), next, reply).unwrap();
                }
            }
        }
    }

    /// 読み取りの関数: 番地は一つ (64 ビット) か二つ (32 ビット) の引数。
    fn answer(&mut self, call: &Invoke) -> Returned {
        assert_eq!(call.target, READER);
        let at = match (self.word, &call.args[1]) {
            (Word::Narrow, &Argument::Value(low)) => low,
            (Word::Wide, &Argument::LongPtr(at)) => sake_num::low_word(at),
            (word, other) => panic!("{word:?} の番地の引数でない: {other:?}"),
        };
        let len = call.args.iter().find_map(|arg| if let Argument::Block(block) = arg { Some(block.len()) } else { None });
        let len = len.unwrap();
        match self.heap.guest().read_vec(Va::new(at), len) {
            Ok(bytes) => Returned { value: 1, blocks: vec![bytes, vec![0; 4]] },
            Err(_) => Returned { value: 0, blocks: vec![vec![0; len], vec![0; 4]] },
        }
    }

    /// 書かれたフレームの AddrPC と AddrReturn の下の語。
    fn walked(&mut self) -> (u32, u32) {
        let frame = self.at(FRAME);
        let words: [u32; 5] = self.heap.guest().words(frame).unwrap();
        (words[0], words[4])
    }
}

/// x86 の鎖を置く。`returns` は下の枠から順の戻り先。
fn chain(process: &mut Process, returns: &[u32]) {
    for (number, &back) in (0_u32..).zip(returns) {
        let at = STACK.wrapping_add(number.wrapping_mul(32));
        let above = process.at(at.wrapping_add(32)).get();
        process.put(at, &[above, back]);
    }
}

proptest! {
    /// x86 は鎖の戻り先を順に AddrPC にし、戻り先が 0 の枠の次で FALSE。読み取りの関数を通しても同じ。
    #[test]
    fn the_x86_walk_follows_the_chain(returns in prop::collection::vec(1..u32::MAX, 0..5), read in prop::bool::ANY) {
        let mut process = Process::new(Word::Narrow);
        chain(&mut process, &returns);
        let end = u32::try_from(returns.len()).unwrap().wrapping_mul(32).wrapping_add(STACK);
        process.put(end, &[0, 0]);
        let first = process.at(STACK).get();
        process.first(0x1000, first, first);
        let read = if read { READER } else { 0 };
        let mut expected = vec![0x1000];
        expected.extend(&returns);
        for (number, &pc) in expected.iter().enumerate() {
            let (moved, calls) = process.walk(read);
            prop_assert_eq!(moved, 1);
            prop_assert_eq!(calls > 0, read != 0);
            let back = expected.get(number.wrapping_add(1)).copied().unwrap_or(0);
            prop_assert_eq!(process.walked(), (pc, back));
        }
        let (moved, _) = process.walk(read);
        prop_assert_eq!(moved, 0);
    }

    /// 関数の表の無い x64 の番地は葉で、スタックの語を順に戻り先にする。
    #[test]
    fn the_x64_leaf_walk_pops_the_stack(returns in prop::collection::vec(1..u32::MAX, 1..5), read in prop::bool::ANY) {
        let mut process = Process::new(Word::Wide);
        for (number, &back) in (0_u32..).zip(&returns) {
            process.put(STACK.wrapping_add(number.wrapping_mul(8)), &[back, 0]);
        }
        let stack = process.at(STACK).get();
        process.first(0x1000, 0, stack);
        // CONTEXT の Rsp と Rip。
        process.put(CONTEXT_AT.wrapping_add(0x98), &[stack, 0]);
        process.put(CONTEXT_AT.wrapping_add(0xF8), &[0x1000, 0]);
        let read = if read { READER } else { 0 };
        let mut expected = vec![0x1000];
        expected.extend(&returns);
        for (number, &pc) in expected.iter().enumerate() {
            let (moved, _) = process.walk(read);
            prop_assert_eq!(moved, 1);
            let back = expected.get(number.wrapping_add(1)).copied().unwrap_or(0);
            prop_assert_eq!(process.walked(), (pc, back));
        }
        let (moved, _) = process.walk(read);
        prop_assert_eq!(moved, 0);
    }
}
