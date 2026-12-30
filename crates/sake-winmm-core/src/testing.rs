//! 試験のゲストのメモリ: [`Window::BASE`] から始まる一続きの入れ物。

use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId, Start, ThreadId};
use sake_winapi::guest::{Memory, Va};
use sake_winapi::step::Halt;

/// 32 ビットのプロセスと走れるスレッドの一つずつある核。
pub(crate) fn kernel() -> (Kernel, ProcessId, ThreadId) {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).expect("核");
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).expect("ページの大きさ")).expect("プロセス");
    let thread = kernel.create_thread(process, Start::Ready).expect("スレッド").0;
    (kernel, process, thread)
}

/// 一続きの入れ物。
#[derive(Debug, Default)]
pub(crate) struct Window(Vec<u8>);

impl Window {
    /// 入れ物の初めの番地。
    pub(crate) const BASE: u32 = 0x100;

    /// 今までに書いた所の終わりまでのバイト (書いていない間は 0)。
    pub(crate) fn written(&self) -> Vec<u8> {
        self.0.clone()
    }

    /// 番地の入れ物の中の位置。
    fn offset(at: Va) -> usize {
        usize::try_from(at.get().checked_sub(Self::BASE).expect("入れ物の中の番地")).expect("32 ビットの位置")
    }
}

impl Memory for Window {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        let bytes = self.0.iter().copied().skip(Self::offset(at)).chain(std::iter::repeat(0));
        for (to, from) in into.iter_mut().zip(bytes) {
            *to = from;
        }
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        let start = Self::offset(at);
        let end = start.saturating_add(bytes.len());
        self.0.resize(self.0.len().max(end), 0);
        for (to, from) in self.0.iter_mut().skip(start).zip(bytes) {
            *to = *from;
        }
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}
