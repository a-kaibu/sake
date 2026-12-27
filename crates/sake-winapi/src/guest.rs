//! 処理の関数から見たゲストのメモリ。

use kome::ProcessId;
pub use sake_isa::{Access, Cause, MemFault};
pub use sake_mem::guest::Va;
use sake_ordered::BTreeMap;

use crate::step::Halt;

/// プロセスごとのゲストのメモリ。
pub trait Memory {
    /// `at` から `into` の長さだけ読む。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    fn load(&mut self, process: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt>;

    /// `at` へ `bytes` を書く。触れられない所があれば、何も書かずに [`Halt::Fault`]。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    fn store(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt>;
}

/// 呼んだプログラムのメモリ。読み書きは書いた順に起こり、触れられない番地で止まる。
pub struct Guest<'a> {
    memory: &'a mut dyn Memory,
    process: ProcessId,
}

impl<'a> Guest<'a> {
    /// プロセス `process` のメモリ。
    pub fn new(memory: &'a mut dyn Memory, process: ProcessId) -> Self {
        Self { memory, process }
    }

    /// `at` から `N` バイトを読む。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn read<const N: usize>(&mut self, at: Va) -> Result<[u8; N], Halt> {
        let mut bytes = [0; N];
        self.memory.load(self.process, at, &mut bytes)?;
        Ok(bytes)
    }

    /// `at` へ `bytes` を書く。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.memory.store(self.process, at, bytes)
    }
}

/// 触れられなかったことを、例外でなく関数の答えにするための分け方。
pub trait OrFault<T> {
    /// 触れられなければ、触れられなかった番地と触れ方を内側の `Err` にする。
    ///
    /// # Errors
    ///
    /// 触れられないことの外の止まり方。
    fn or_fault(self) -> Result<Result<T, MemFault>, Halt>;
}

impl<T> OrFault<T> for Result<T, Halt> {
    fn or_fault(self) -> Result<Result<T, MemFault>, Halt> {
        match self {
            Ok(value) => Ok(Ok(value)),
            Err(Halt::Fault(fault)) => Ok(Err(fault)),
            Err(halt @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Broken(_))) => Err(halt),
        }
    }
}

/// 番地からバイトへの表。無い番地は触れられない。
impl Memory for BTreeMap<u32, u8> {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        for (byte, addr) in into.iter_mut().zip(at.get()..) {
            *byte = *self.get(&addr).ok_or(missing(addr, Access::Read))?;
        }
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        if let Some((_, addr)) = bytes.iter().zip(at.get()..).find(|(_, addr)| !self.contains_key(addr)) {
            return Err(missing(addr, Access::Write));
        }
        for (byte, addr) in bytes.iter().zip(at.get()..) {
            *self.get_mut(&addr).ok_or(missing(addr, Access::Write))? = *byte;
        }
        Ok(())
    }
}

/// ページの無い番地 `addr` に触れた。
const fn missing(addr: u32, access: Access) -> Halt {
    Halt::Fault(MemFault { addr, access, cause: Cause::NotPresent })
}
