//! パイプの関数の処理 ([`sake_kernel32_core::pipe::calls`]) の触る所を、呼び出しの文脈にする。

use kome::{ObjectId, ProcessId, SignalOp, ThreadId};
use sake_core::end::Broken;
use sake_kernel32_core::handles::Object;
use sake_kernel32_core::notice::Sheet;
use sake_kernel32_core::pipe::answer::Answering;
pub use sake_kernel32_core::pipe::calls::Calls;
use sake_kernel32_core::pipe::flow::{Reach, World};
use sake_kernel32_core::pipe::link::Mode;
use sake_kernel32_core::pipe::table::types::Asked;
use sake_kernel32_core::ports::calls::Receiving;
use sake_winapi::guest::{Memory as _, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::{EndKey, FoldedPath, Pipes};
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::handles::Handle;
use crate::win::kernel32::ports::{self, Packet, PortKey};
use crate::win::kernel32::{Kernel32, needs};

/// 表の行が処理の関数に渡す状態。
pub fn calls<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Calls<Name = FoldedPath> {
    ctx
}

impl Sheet for Ctx<'_, '_, Kernel32> {
    fn width(&self) -> Word {
        needs::word(self)
    }

    fn object(&self, handle: u32) -> Option<Object> {
        self.core().handles.get(Handle(handle))
    }

    fn read(&mut self, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        let process = self.process();
        self.env().load(process, at, into)
    }

    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        Receiving::write(self, at, bytes)
    }

    fn signal(&mut self, object: ObjectId, value: u64) -> Result<(), Halt> {
        let process = self.process();
        self.env().kernel.signal(process, object, SignalOp::Set(value))?;
        Ok(())
    }

    fn retain(&mut self, object: ObjectId) -> Result<(), Halt> {
        let process = self.process();
        self.env().kernel.retain_object(process, object)?;
        Ok(())
    }

    fn release(&mut self, object: ObjectId) -> Result<(), Halt> {
        let process = self.process();
        self.env().kernel.release_object(process, object)?;
        Ok(())
    }
}

impl Reach for Ctx<'_, '_, Kernel32> {
    fn alive(&mut self, process: ProcessId) -> bool {
        self.env().alive(process)
    }

    fn signal(&mut self, process: ProcessId, object: ObjectId, value: u64) -> Result<(), Halt> {
        Reach::signal(self.env(), process, object, value)
    }

    fn release(&mut self, process: ProcessId, object: ObjectId) -> Result<(), Halt> {
        Reach::release(self.env(), process, object)
    }

    fn write(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        Reach::write(self.env(), process, at, bytes)
    }
}

impl World for Ctx<'_, '_, Kernel32> {
    type Name = FoldedPath;

    fn pipes(&mut self) -> &mut Pipes {
        &mut self.dll_mut().pipes
    }

    fn post(&mut self, process: ProcessId, port: PortKey, packet: Packet) -> Result<(), Halt> {
        let (dll, _, env) = self.parts();
        ports::post_to(dll, process, env, port, packet)
    }
}

impl Answering for Ctx<'_, '_, Kernel32> {
    fn told(&self, end: EndKey, mode: Mode, asked: Asked) -> Result<[(u32, u32); 4], Broken> {
        self.dll().pipes.told(end, mode, asked)
    }
}

impl Calls for Ctx<'_, '_, Kernel32> {
    fn caller(&self) -> (ThreadId, ProcessId) {
        (self.thread(), self.process())
    }

    fn wake_signal(&mut self) -> Result<ObjectId, Halt> {
        Receiving::signal(self)
    }

    fn writable(&mut self, at: Va, len: usize) -> Result<(), Halt> {
        let process = self.process();
        self.env().writable(process, at, len)
    }

    fn bytes(&mut self, at: Va, len: usize) -> Result<Vec<u8>, Halt> {
        let process = self.process();
        abi::read_vec(process, self.env(), at, len).map_err(crate::win::step::touched)
    }
}
