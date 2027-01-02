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
    /// 呼んだ関数の枠の上の状態を、記録の欄だけに書く。
    #[test]
    fn the_callers_frame_is_captured(values in prop::array::uniform8(any::<u32>()), ebp in any::<u32>(), eip in any::<u32>()) {
        let mut state = state();
        let frame = AT.wrapping_add(0x800);
        for (reg, value) in Reg::ALL.into_iter().zip(values) {
            state.registers.set_reg(reg, value);
        }
        state.registers.set_reg(Reg::Ebp, frame);
        state.heap.guest().write_words(Va::new(frame), &[ebp, eip])?;
        prop_assert_eq!(capture_context(&mut state, (Va::new(AT),))?, Answer::new(frame.wrapping_add(8)));
        let mut expected = state.registers;
        expected.set_reg(Reg::Ebp, ebp);
        expected.set_reg(Reg::Esp, frame.wrapping_add(8));
        let whole = encode(&expected, eip);
        let written = state.heap.read(Va::new(AT), 0x2CC);
        for (at, (byte, register)) in written.iter().zip(whole).enumerate().skip(4) {
            let inside = CAPTURED.iter().any(|(from, to)| (*from..*to).contains(&at));
            prop_assert_eq!(*byte, if inside { register } else { FILL });
        }
        prop_assert_eq!(state.heap.read(Va::new(AT), 4), CAPTURED_FLAGS.to_le_bytes().to_vec());
    }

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
