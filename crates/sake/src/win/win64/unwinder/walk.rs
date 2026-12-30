//! 巻き戻しが読むゲストのメモリと関数の表。

use kome::ProcessId;
use sake_isa::Addr64;
use sake_kernel32_core::memory::regions::Wide;
use sake_win64::context::CONTEXT;
use sake_win64::unwind::{self, Function};

use super::super::gate::near;
use crate::guest::Va;
use crate::pe::Functions;
use crate::win::Env;
use crate::win::env::abi::{self, GuestError};

/// 置いた x64 のイメージ一つと、その関数の表。
#[derive(Clone, Copy)]
pub(super) struct Placed {
    pub(super) base: u32,
    pub(super) table: Functions,
}

/// ゲストのメモリを読み書きする手。
pub(super) struct Memory<'a, 'e> {
    pub(super) process: ProcessId,
    pub(super) env: &'a mut Env<'e>,
    /// 口を呼んだ所 (4 GiB より上の番地を言うときに添える)。
    pub(super) rip: u64,
}

impl Memory<'_, '_> {
    pub(super) fn at(&self, addr: u64) -> Result<Va, GuestError> {
        Ok(Va::new(near(self.rip, addr)?))
    }

    pub(super) fn read<const N: usize>(&mut self, addr: u64) -> Result<[u8; N], GuestError> {
        let at = self.at(addr)?;
        let mut out = [0; N];
        abi::read_into(self.process, self.env, at, &mut out)?;
        Ok(out)
    }

    pub(super) fn word(&mut self, addr: u64) -> Result<u64, GuestError> {
        self.read(addr).map(u64::from_le_bytes)
    }

    pub(super) fn write(&mut self, addr: u64, bytes: &[u8]) -> Result<(), GuestError> {
        let at = self.at(addr)?;
        abi::write_bytes(self.process, self.env, at, bytes)
    }

    pub(super) fn context(&mut self, addr: u64) -> Result<Vec<u8>, GuestError> {
        let at = self.at(addr)?;
        abi::read_vec(self.process, self.env, at, CONTEXT)
    }

    /// 表の `index` 番目の項目。
    pub(super) fn entry(&mut self, image: Placed, index: u32) -> Result<Option<Function>, GuestError> {
        let Some(rva) = image.table.entry(index) else { return Ok(None) };
        Ok(Some(Function::from_bytes(self.read(Wide { base: u64::from(image.base), offset: u64::from(rva) }.address())?)))
    }
}

/// 巻き戻しが読むプログラム。
pub(super) struct Walk<'m, 'a, 'e> {
    pub(super) memory: &'m mut Memory<'a, 'e>,
    pub(super) image: Placed,
    /// 表の項目を読めなかった理由。
    pub(super) failed: Option<GuestError>,
}

impl unwind::Guest<GuestError> for Walk<'_, '_, '_> {
    fn load(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), GuestError> {
        let at = self.memory.at(at.get())?;
        abi::read_into(self.memory.process, self.memory.env, at, out)
    }

    fn function(&mut self, rva: u32) -> Option<Function> {
        let (memory, image) = (&mut *self.memory, self.image);
        match image.table.search(rva, |index| memory.entry(image, index)) {
            Ok(found) => found.map(|(_, function)| function),
            // 表を読めなければ、巻き戻しは壊れた情報として止まる。読めなかった理由は呼んだ側へ渡す。
            Err(failed) => {
                self.failed = Some(failed);
                None
            }
        }
    }
}
