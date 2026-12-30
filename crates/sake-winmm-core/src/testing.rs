//! 試験のゲストのメモリ: [`Window::BASE`] から始まる一続きの入れ物。

use kome::ProcessId;
use sake_winapi::guest::{Memory, Va};
use sake_winapi::step::Halt;

/// 書かれた所までを覚える入れ物。
#[derive(Debug, Default)]
pub(crate) struct Window(Vec<u8>);

impl Window {
    /// 入れ物の初めの番地。
    pub(crate) const BASE: u32 = 0x100;

    /// 書かれたバイト。
    pub(crate) fn written(&self) -> Vec<u8> {
        self.0.clone()
    }
}

impl Memory for Window {
    fn load(&mut self, _: ProcessId, _: Va, into: &mut [u8]) -> Result<(), Halt> {
        for (to, from) in into.iter_mut().zip(self.0.iter().copied().chain(std::iter::repeat(0))) {
            *to = from;
        }
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        assert_eq!(at.get(), Self::BASE);
        self.0 = bytes.to_vec();
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}
