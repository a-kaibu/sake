use proptest::prelude::*;

use super::*;
use crate::thread::calls::tests::{State, state};

/// CONTEXT の番地。
const AT: u32 = 0x4000;
/// 何も書かれていない所のバイト。
const FILL: u8 = 0xCC;

impl Registers for State {
    fn guest(&mut self) -> Guest<'_> {
        self.heap.guest()
    }

    fn seen(&self, _: ThreadId) -> Result<Cpu, Halt> {
        Ok(self.registers)
    }
}

proptest! {
    /// 求めた部分の欄だけがレジスタの値になり、他の欄は前のまま。
    #[test]
    fn only_the_asked_parts_are_written(parts in 0_u32..0x40, marked in any::<bool>(), eip in any::<u32>()) {
        let mut state = state();
        state.registers.eip = eip;
        let flags = parts | if marked { CONTEXT_I386 } else { 0 };
        state.heap.guest().write(Va::new(AT), &flags.to_le_bytes())?;
        prop_assert_eq!(get_thread_context(&mut state, (CURRENT_THREAD, Va::new(AT)))?, Answer::new(1));
        let whole = encode(&state.registers, eip);
        let asked: Vec<(usize, usize)> = (0..6).map(|bit| 1 << bit).filter(|flag| parts & flag != 0).filter_map(part).collect();
        let written = state.heap.read(Va::new(AT), 0x2CC);
        for (at, (byte, register)) in written.iter().zip(whole).enumerate().skip(4) {
            let inside = asked.iter().any(|(from, to)| (*from..*to).contains(&at));
            prop_assert_eq!(*byte, if inside { register } else { FILL });
        }
        prop_assert_eq!(state.heap.read(Va::new(AT), 4), (flags | CONTEXT_I386).to_le_bytes().to_vec());
        state.heap.guest().write(Va::new(AT), &(flags | XSTATE).to_le_bytes())?;
        prop_assert_eq!(get_thread_context(&mut state, (CURRENT_THREAD, Va::new(AT)))?, Answer::fail(WinError::INVALID_PARAMETER, 0));
        prop_assert_eq!(get_thread_context(&mut state, (Handle(0x40), Va::new(AT)))?, Answer::fail(WinError::INVALID_HANDLE, 0));
    }
}
