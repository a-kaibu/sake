//! 処理の関数の、メモリとヒープの口 ([`Blocks`]) を、実行の環境につなぐ。

use sake_kernel32_core::memory::heaps::Which;
use sake_winapi::alloc::Blocks;
use sake_winapi::error::WinError;
use sake_winapi::guest::Memory;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::stopped;
use crate::win::ctx::{Ctx, DllState};
use crate::win::{Env, Windows};
use crate::guest::Va;

const API: &str = "oleaut32 のヒープ";

/// 呼んだスレッドの、メモリとヒープ。
pub struct Calling<'a, 'e> {
    win: &'a mut Windows,
    env: &'a mut Env<'e>,
    thread: kome::ThreadId,
    id: kome::ProcessId,
    word: Word,
}

impl<'e, D: DllState> Ctx<'_, 'e, D> {
    /// 呼んだスレッドの、メモリとヒープを借りる。
    pub const fn calling<'a>(&'a mut self) -> Calling<'a, 'e> {
        let thread = self.thread();
        let id = self.process();
        let word = if self.view().is_wide() { Word::Wide } else { Word::Narrow };
        let (win, env) = self.whole();
        Calling { win, env, thread, id, word }
    }
}

impl Memory for Calling<'_, '_> {
    fn load(&mut self, process: kome::ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        self.env.load(process, at, into)
    }

    fn store(&mut self, process: kome::ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.env.store(process, at, bytes)
    }

    fn writable(&mut self, process: kome::ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        self.env.writable(process, at, len)
    }
}

impl Blocks for Calling<'_, '_> {
    fn process(&self) -> kome::ProcessId {
        self.id
    }

    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        self.win.with_arena(self.env, API, self.word, |arena| arena.alloc(Which::Process, size, zeroed)).map_err(stopped)
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        Ok(self.win.free_process_block(start))
    }

    fn keep_error(&mut self, error: WinError) -> Result<(), Halt> {
        self.win.set_last_error(self.env, self.thread, error).map_err(stopped)
    }
}
