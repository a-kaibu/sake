//! クリティカルセクションの関数の処理 ([`sake_kernel32_core::critical::calls`]) の触る所を、呼び出しの文脈にする。

use kome::{ObjectId, SignalMode, SignalSpec, ThreadId};
pub use sake_kernel32_core::critical::calls::Criticals;
use sake_kernel32_core::critical::records::Critical;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use crate::win::ctx::Ctx;
use crate::win::kernel32::park::Benches;
use crate::win::kernel32::{Kernel32, needs};

/// 表の行が処理の関数に渡す状態。
pub fn critical<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Criticals {
    ctx
}

impl Criticals for Ctx<'_, '_, Kernel32> {
    fn critical(&mut self) -> &mut Critical {
        &mut self.dll_mut().critical
    }

    fn width(&self) -> Word {
        needs::word(self)
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn caller(&self) -> ThreadId {
        self.thread()
    }

    fn create_wake(&mut self) -> Result<ObjectId, Halt> {
        let process = self.process();
        Ok(self.env().kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1))?)
    }

    fn wake(&mut self, signal: ObjectId) -> Result<(), Halt> {
        Benches::raise(self, signal)
    }

    fn release(&mut self, signal: ObjectId) -> Result<(), Halt> {
        let process = self.process();
        self.env().kernel.release_object(process, signal)?;
        Ok(())
    }

    fn system_block(&mut self, len: u32) -> Result<Va, Halt> {
        match needs::system_block(self, len).map_err(crate::win::step::stopped)? {
            Ok(base) => Ok(base),
            Err(resource) => Err(Halt::Exhausted(resource)),
        }
    }
}
