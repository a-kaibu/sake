//! 性質の試験が使う、メモリとヒープの模型。

use sake_winapi::alloc::{Blocks, Dated};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, ProcessId, Va, sole_process};
use sake_winapi::step::Halt;

/// ヒープの先頭。
const HEAP: u32 = 0x1000;
/// 読み書きできる範囲の終わり。
const END: u32 = 0x8000;

/// 一つのプロセスのメモリとヒープ。
pub(crate) struct Fake {
    pub(crate) memory: sake_ordered::BTreeMap<u32, u8>,
    /// 取って放していないブロックの大きさ。
    pub(crate) blocks: sake_ordered::BTreeMap<u32, u32>,
    next: u32,
    pub(crate) error: Option<WinError>,
}

impl Fake {
    pub(crate) fn new() -> Fake {
        Fake { memory: (0x10..END).map(|at| (at, 0xCC)).collect(), blocks: sake_ordered::BTreeMap::default(), next: HEAP, error: None }
    }

    pub(crate) fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    pub(crate) fn read(&mut self, at: u32, len: u32) -> Vec<u8> {
        self.guest().read_vec(Va::new(at), sake_num::host_len(len)).unwrap()
    }
}

sake_winapi::forward_memory!(Fake, memory);

impl Blocks for Fake {
    fn process(&self) -> ProcessId {
        sole_process()
    }

    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        let start = self.next;
        let Some(next) = start.checked_add(size).and_then(|end| end.checked_next_multiple_of(16)).and_then(|end| end.checked_add(16)).filter(|end| *end <= END) else {
            return Ok(None);
        };
        self.next = next;
        self.blocks.insert(start, size);
        if zeroed {
            self.guest().write(Va::new(start), &vec![0; sake_num::host_len(size)])?;
        }
        Ok(Some(start))
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        Ok(self.blocks.remove(&start).is_some())
    }

    fn keep_error(&mut self, error: WinError) -> Result<(), Halt> {
        self.error = Some(error);
        Ok(())
    }
}

impl Dated for Fake {
    fn this_year(&mut self) -> u32 {
        2026
    }
}
