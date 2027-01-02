use std::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ThreadId};
use proptest::prelude::*;

use super::*;
use crate::thread::calls::tests::{State, state};
use crate::thread::settings::Habits;

/// ID の出力先。
const OUT: u32 = 0x1000;

impl Creating for State {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn image_stack(&self) -> StackSizes {
        StackSizes { reserve: 0x10_0000, commit: 0x1000 }
    }

    fn bear(&mut self, newborn: Newborn) -> Result<Option<u32>, Halt> {
        if self.ready == 0 {
            return Ok(None);
        }
        let id = self.records().mint();
        let (thread, exit) = (ThreadId::saved(3, NonZeroU32::MIN, InstanceId::new(1)), ObjectId::saved(4, NonZeroU32::MIN, InstanceId::new(1)));
        self.records().open(id, thread, exit, Habits::START, 1);
        self.born = Some(newborn);
        Ok(Some(id))
    }
}

proptest! {
    /// 作ったスレッドは渡した開始関数・値・旗で始まり、ハンドルは書いた ID のスレッドを全ての権利で指す。作れなければハンドルも ID も無い。
    #[test]
    fn a_thread_is_born_with_its_handle(start in any::<u32>(), value in any::<u32>(), flags in any::<u32>(), room in any::<bool>(), which in 0_u32..2) {
        let mut state = state();
        state.ready = usize::from(room);
        let flags = flags & 0xFF;
        let (zero, out) = (Va::new(0), Va::new(OUT));
        let answer = match which {
            0 => create_remote_thread(&mut state, (CURRENT_PROCESS, zero, DataLength(0), Va::new(start), Param(value), Flags(flags), out)),
            _ => create_remote_thread_ex(&mut state, (CURRENT_PROCESS, zero, DataLength(0), Va::new(start), Param(value), Flags(flags), zero, out)),
        }?;
        if !room {
            prop_assert_eq!(answer, Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
            prop_assert!(state.handles.is_empty() && state.memory.byte(OUT).is_none());
            return Ok(());
        }
        let born = state.born.unwrap();
        let begin = if flags & CREATE_SUSPENDED == 0 { Start::Ready } else { Start::Suspended };
        prop_assert_eq!((born.start, born.parameter, born.begin), (Va::new(start), Param(value), begin));
        let id = u32::from_le_bytes(Guest::sole(&mut state.memory).read(out)?);
        prop_assert_eq!(state.object(Handle(answer.value)), Some(Object::Thread(ThreadRef { id, access: ThreadRef::ALL_ACCESS })));
        prop_assert_eq!(create_remote_thread(&mut state, (Handle(0x40), zero, DataLength(0), Va::new(start), Param(value), Flags(flags), zero))?, Answer::fail(WinError::INVALID_HANDLE, 0));
    }
}
