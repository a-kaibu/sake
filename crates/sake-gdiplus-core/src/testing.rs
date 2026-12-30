//! 試験で共通の、一続きの領域だけがある偽のゲストのメモリ。

use kome::ProcessId;
use sake_winapi::guest::{Access, Cause, Guest, MemFault, Memory, Va};
use sake_winapi::step::Halt;

/// 領域の初めの番地。
pub(crate) const BASE: u32 = 0x1000;

/// 領域のバイト数。
pub(crate) const PLACES: usize = 256;

/// `BASE` から `PLACES` バイトだけに触れられるメモリ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mapped {
    bytes: Vec<u8>,
}

impl Mapped {
    pub(crate) fn new(filled: &[u8]) -> Self {
        Self { bytes: filled.to_vec() }
    }

    pub(crate) fn guest(&mut self) -> Guest<'_> {
        Guest::sole(self)
    }

    /// `at` からの `len` バイトの範囲。外なら `None`。
    fn range(&self, at: Va, len: usize) -> Option<std::ops::Range<usize>> {
        let start = usize::try_from(at.get().checked_sub(BASE)?).ok()?;
        let end = start.checked_add(len)?;
        (end <= self.bytes.len()).then_some(start..end)
    }

    pub(crate) fn read(&self, at: u32) -> Option<u32> {
        let range = self.range(Va::new(at), 4)?;
        Some(u32::from_le_bytes(self.bytes.get(range)?.try_into().ok()?))
    }

    /// 初めから `at` バイトの後の `len` バイト。外なら `None`。
    pub(crate) fn bytes(&self, at: usize, len: usize) -> Option<&[u8]> {
        self.bytes.get(at..at.checked_add(len)?)
    }

    /// `at` から 32 ビットの値を順に置く。全部が領域に入らなければ `None`。
    pub(crate) fn put_words(&mut self, at: u32, words: &[u32]) -> Option<()> {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        self.put(at, &bytes)
    }

    pub(crate) fn put(&mut self, at: u32, bytes: &[u8]) -> Option<()> {
        let range = self.range(Va::new(at), bytes.len())?;
        self.bytes.get_mut(range)?.copy_from_slice(bytes);
        Some(())
    }
}

/// 触れられなかった番地の止まり方。比べるのは止まったことだけである。
pub(crate) fn fault() -> Halt {
    Halt::Fault(MemFault { addr: 0, access: Access::Read, cause: Cause::NotPresent })
}

impl Memory for Mapped {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        let range = self.range(at, into.len()).ok_or_else(fault)?;
        into.copy_from_slice(self.bytes.get(range).ok_or_else(fault)?);
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.put(at.get(), bytes).ok_or_else(fault)
    }

    fn writable(&mut self, _: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        self.range(at, len).map(|_| ()).ok_or_else(fault)
    }
}
