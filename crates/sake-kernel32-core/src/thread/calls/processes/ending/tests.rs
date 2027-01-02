use std::num::NonZeroU32;

use kome::{InstanceId, ObjectId};
use proptest::prelude::*;
use sake_core::end::Broken;
use sake_winapi::error::STILL_ACTIVE;
use sake_winapi::guest::Guest;

use super::*;
use crate::handles::ChildProcess;
use crate::testing::{self, Bytes};
use crate::thread::affinity::Mask;

/// 終了コードの出力先。
const OUT: u32 = 0x1000;
/// 子のハンドルと、子でないハンドル。
const CHILD: Handle = Handle(4);
const OTHER: Handle = Handle(8);

struct World {
    own: ProcessId,
    child: ProcessId,
    code: Option<u32>,
    memory: Bytes,
}

impl Processes for World {
    fn object(&self, handle: Handle) -> Option<Object> {
        (handle == CHILD).then_some(Object::ChildProcess(ChildProcess { process: self.child, exit: ObjectId::saved(1, NonZeroU32::MIN, InstanceId::new(1)) }))
    }

    fn own(&self) -> ProcessId {
        self.own
    }

    fn exit_code(&self, _: ProcessId) -> Result<Option<u32>, Halt> {
        Ok(self.code)
    }

    fn affinity(&self, _: ProcessId) -> Result<Mask, Halt> {
        Err(Halt::Broken(Broken::State("割り当ては見ない")))
    }

    fn confine(&mut self, _: ProcessId, _: Mask) -> Result<(), Halt> {
        Err(Halt::Broken(Broken::State("割り当ては変えない")))
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }
}

impl Ending for World {
    fn kill(&mut self, child: ProcessId, code: ExitNumber) -> Result<(), Halt> {
        assert_eq!(child, self.child);
        self.code = Some(code.0);
        Ok(())
    }
}

/// 子の終了コードとして書かれる値。
fn asked(world: &mut World) -> Result<u32, Halt> {
    assert_eq!(get_exit_code_process(world, (CHILD, Va::new(OUT)))?, Answer::new(TRUE));
    Ok(u32::from_le_bytes(Guest::sole(&mut world.memory).read(Va::new(OUT))?))
}

proptest! {
    /// 子は一度だけ終わらせられ、終了コードは初めのもののまま。自分は離れる。
    #[test]
    fn a_child_is_killed_once(first in any::<u32>(), second in any::<u32>()) {
        let (mut kernel, own) = testing::process();
        let mut world = World { own, child: testing::another(&mut kernel), code: None, memory: Bytes::default() };
        prop_assert_eq!(asked(&mut world)?, STILL_ACTIVE);
        prop_assert_eq!(TerminateProcess::leave(&mut world, (CHILD, ExitNumber(first)))?, Step::Done(Answer::new(TRUE)));
        prop_assert_eq!(TerminateProcess::leave(&mut world, (CHILD, ExitNumber(second)))?, Step::Done(Answer::fail(WinError::ACCESS_DENIED, FALSE)));
        prop_assert_eq!(asked(&mut world)?, first);
        prop_assert_eq!(TerminateProcess::leave(&mut world, (OTHER, ExitNumber(first)))?, Step::Done(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
        prop_assert_eq!(get_exit_code_process(&mut world, (OTHER, Va::new(OUT)))?, Answer::fail(WinError::INVALID_HANDLE, FALSE));
        prop_assert_eq!(TerminateProcess::leave(&mut world, (CURRENT_PROCESS, ExitNumber(second)))?, Step::Ask(Departure::KillProcess(second), ()));
    }
}
