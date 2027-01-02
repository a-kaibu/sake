//! 他のプロセスのメモリの関数の性質: 権利を確かめ、写せた分だけを写し、始めのページの権限に従う。

use sake_geom::Span;
use proptest::prelude::*;
use sake_winapi::args::{DataLength, Handle, Number, ProcessNumber, Protection};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{
    OtherMemory, read_process_memory, toolhelp_read_process_memory, virtual_alloc_ex, virtual_free_ex, virtual_lock, virtual_protect_ex, virtual_query_ex,
    virtual_unlock, write_process_memory,
};
use crate::handles::Object;
use crate::memory::space::entry::VirtualMemory as _;
use crate::memory::space::entry::tests::One;
use crate::memory::space::query::{BasicInfo, Look};
use crate::testing::process;
use crate::thread::access::CURRENT_PROCESS;

const FROM: u32 = 0x1000;
const TO: u32 = 0x8000;
const COUNT: u32 = 0x100;
const OWN: u32 = 8;
/// 権利を持たないプロセスのハンドル。
const BARE: Handle = Handle(4);

/// `FROM` から `readable` バイトと `TO` から `writable` バイト、数の受け取り先を持つ。
fn laid(readable: u32, writable: u32) -> One {
    let (_, process) = process();
    let memory = (FROM..FROM.wrapping_add(readable)).chain(TO..TO.wrapping_add(writable)).chain(COUNT..COUNT.wrapping_add(4)).map(|at| (at, at.to_le_bytes()[0])).collect();
    One { memory, process, old: 4, protected: Vec::new(), held: false }
}

fn word(state: &One, at: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|offset| state.memory.get(&at.wrapping_add(u32::try_from(offset).unwrap_or_default())).copied().unwrap_or_default()))
}

impl OtherMemory for One {
    fn object(&self, handle: Handle) -> Option<Object> {
        (handle == BARE).then_some(Object::Process(0))
    }

    fn own_pid(&self) -> u32 {
        OWN
    }

    fn runs(&self, pid: u32) -> bool {
        pid == OWN
    }

    fn look(&mut self, at: u32) -> Result<Look, Halt> {
        Ok(Look::Page { protect: self.old, end: at.wrapping_add(0x1000) })
    }

    fn readable(&mut self, Span { start: at, len }: Span<u32>) -> Result<bool, Halt> {
        Ok((at..at.wrapping_add(len)).all(|byte| self.memory.contains_key(&byte)))
    }

    fn probe(&mut self, at: Va, len: u32) -> Result<(), Halt> {
        self.guest().read_vec(at, usize::try_from(len).unwrap_or_default()).map(|_| ())
    }

    fn hold_pages(&mut self, _: Span<u32>, hold: bool) -> bool {
        let changed = hold || self.held;
        self.held = hold;
        changed
    }
}

fn args(size: u32) -> (Handle, Va, Va, DataLength, Va) {
    (CURRENT_PROCESS, Va::new(FROM), Va::new(TO), DataLength(size), Va::new(COUNT))
}

pub(crate) fn value(answer: Result<Answer, Halt>) -> Result<(u32, Option<WinError>), TestCaseError> {
    answer.map(|answer| (answer.value, answer.error)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))
}

proptest! {
    #[test]
    fn a_copy_moves_what_it_can(size in 1_u32..0x300, readable in 0_u32..0x300, writable in 0_u32..0x300) {
        let mut state = laid(readable, writable);
        let got = value(read_process_memory(&mut state, args(size)))?;
        // 一ページの中の一まとまりは、全て読めて全て書けるときだけ写る。
        let done = if readable < size || writable < size { 0 } else { size };
        prop_assert_eq!(word(&state, COUNT), done);
        prop_assert_eq!(got, if done == size { (TRUE, None) } else { (FALSE, Some(WinError::PARTIAL_COPY)) });
        for offset in 0..done {
            prop_assert_eq!(state.memory.get(&TO.wrapping_add(offset)), Some(&FROM.wrapping_add(offset).to_le_bytes()[0]));
        }
    }

    #[test]
    fn a_write_follows_the_first_page(size in 1_u32..0x100, protect in prop_oneof![Just(1_u32), Just(4), Just(0x20), Just(0x120)]) {
        let mut state = laid(0x100, 0x100);
        state.old = protect;
        let got = value(write_process_memory(&mut state, (CURRENT_PROCESS, Va::new(TO), Va::new(FROM), DataLength(size), Va::new(COUNT))))?;
        prop_assert_eq!(got.0 == TRUE, protect != 1);
        prop_assert_eq!(state.protected.clone(), if protect == 0x20 { vec![0x40, 0x20] } else { Vec::new() });
        let written = state.memory.get(&TO) == Some(&FROM.to_le_bytes()[0]);
        prop_assert_eq!(written, protect == 4 || protect == 0x20 || TO.to_le_bytes()[0] == FROM.to_le_bytes()[0]);
    }

    #[test]
    fn a_process_is_asked_only_with_the_right(addr in any::<u32>(), length in BasicInfo::LEN..64) {
        let mut state = laid(0, 0);
        let denied = (0, Some(WinError::ACCESS_DENIED));
        prop_assert_eq!(value(virtual_alloc_ex(&mut state, (BARE, Va::new(addr), DataLength(1), Number(0), Protection(4))))?, denied);
        prop_assert_eq!(value(virtual_free_ex(&mut state, (BARE, Va::new(addr), DataLength(0), Number(0))))?, denied);
        prop_assert_eq!(value(virtual_query_ex(&mut state, (BARE, Va::new(addr), Va::new(TO), DataLength(length))))?, denied);
        prop_assert_eq!(value(virtual_protect_ex(&mut state, (BARE, Va::new(addr), DataLength(1), Protection(4), Va::new(COUNT))))?, denied);
        prop_assert_eq!(word(&state, COUNT), 0);
        prop_assert!(state.protected.is_empty());
    }

    #[test]
    fn a_number_names_only_this_process(pid in 0x1000_u32..0x2000) {
        let mut state = laid(16, 16);
        let call = |state: &mut One, pid| toolhelp_read_process_memory(state, (ProcessNumber(pid), Va::new(FROM), Va::new(TO), DataLength(16), Va::new(COUNT)));
        prop_assert_eq!(value(call(&mut state, pid))?, (FALSE, Some(WinError::INVALID_PARAMETER)));
        prop_assert_eq!(value(call(&mut state, OWN))?, (TRUE, None));
    }

    #[test]
    fn pages_are_held_only_after_they_are_read(size in 1_u32..0x100, readable in 0_u32..0x100) {
        let mut state = laid(readable, 0);
        let got = value(virtual_lock(&mut state, (Va::new(FROM), DataLength(size))))?;
        prop_assert_eq!(got.0 == TRUE, readable >= size);
        prop_assert_eq!(state.held, readable >= size);
        prop_assert_eq!(value(virtual_unlock(&mut state, (Va::new(FROM), DataLength(size))))?.0 == TRUE, readable >= size);
    }
}
