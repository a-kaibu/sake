use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Halt, Operation, Step};
use sake_winapi::word::Word;

use super::{Ansi, EnumerateLoadedModules, Host, Listed, Listing};

const ME: Handle = Handle(0xFFFF_FFFF);
const PROGRAM: u32 = 0x1000;

struct Process {
    heap: SoleHeap,
    modules: Vec<Listed>,
    word: Word,
}

struct Borrowed<'a>(&'a mut Process);

impl Listing for Borrowed<'_> {
    fn modules(&mut self) -> Result<Vec<Listed>, Halt> {
        Ok(self.0.modules.clone())
    }

    fn guest(&mut self) -> Guest<'_> {
        self.0.heap.guest()
    }

    fn word(&mut self) -> Word {
        self.0.word
    }

    fn code_page(&mut self) -> CodePage {
        CodePage::Western
    }
}

struct Fake;

impl Host for Fake {
    type Listing<'a> = Borrowed<'a>;
}

/// SizeOfImage が `size` の像の見出しを一つ置き、その基底を返す。
fn image(heap: &mut SoleHeap, size: u32) -> u32 {
    let base = heap.take(0x100, true).unwrap().unwrap();
    heap.guest().write_words(Va::new(base), &[0x5A4D]).unwrap();
    heap.guest().write_words(Va::new(base.wrapping_add(0x3C)), &[0x40]).unwrap();
    heap.guest().write_words(Va::new(base.wrapping_add(0x90)), &[size]).unwrap();
    base
}

proptest! {
    /// 順に渡し、`stop` 回目の呼び出しが 0 を返すとそこで止まる。
    #[test]
    fn the_callback_sees_each_module(sizes in proptest::collection::vec(1_u32..0x10_0000, 1..5), stop in 1_usize..8, wide in any::<bool>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let mut heap = SoleHeap::new();
        let modules: Vec<Listed> = sizes.iter().map(|&size| Listed { base: image(&mut heap, size), path: b"C:\\a.dll".to_vec() }).collect();
        let mut process = Process { heap, modules, word };
        let args = (ME, Va::new(PROGRAM), Va::new(7));
        let mut step = EnumerateLoadedModules::<Fake, Ansi>::start(Borrowed(&mut process), args).unwrap();
        let mut seen = Vec::new();
        while let Step::Ask(Invoke { target, args }, next) = step {
            prop_assert_eq!(target, PROGRAM);
            seen.push(args.iter().rev().nth(1).cloned().unwrap());
            let reply = Returned { value: u32::from(seen.len() < stop), blocks: Vec::new() };
            step = EnumerateLoadedModules::<Fake, Ansi>::resume(Borrowed(&mut process), next, reply).unwrap();
        }
        let Step::Done(answer) = step else { return Err(TestCaseError::fail("終わらない")) };
        prop_assert_eq!(answer.value, 1);
        let expected: Vec<Argument> = sizes.iter().take(stop).map(|&size| Argument::Value(size)).collect();
        prop_assert_eq!(seen, expected);
    }
}
