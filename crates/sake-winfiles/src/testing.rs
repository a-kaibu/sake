//! 試験の偽のゲストのメモリと、開いたファイルが一つある世界。

use sake_host::{FileToken, HostPath};
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::sync::EndKey;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::files::{Access, Files, Opening, Share};
use crate::seek::Seeking;

/// ファイルのハンドル。
pub(crate) const FILE: u32 = 4;
/// NUL の装置のハンドル。
pub(crate) const NUL: u32 = 8;
/// 何も指さないハンドル。
pub(crate) const CONSOLE_LESS: u32 = 12;

/// 根からの部分 `parts` の道筋。
pub(crate) fn path(parts: &[&str]) -> HostPath {
    HostPath::new(parts.iter().map(|part| sake_text::Wtf8::from(*part)).collect())
}

/// `at` から `into` の長さだけ読む (書いていない番地は 0)。
pub(crate) fn load(memory: &BTreeMap<u32, u8>, at: Va, into: &mut [u8]) {
    for (byte, address) in into.iter_mut().zip(at.get()..) {
        *byte = memory.get(&address).copied().absent(Absent::NotFound, 0);
    }
}

/// `at` へ `bytes` を書く。
pub(crate) fn store(memory: &mut BTreeMap<u32, u8>, at: Va, bytes: &[u8]) {
    for (&byte, address) in bytes.iter().zip(at.get()..) {
        memory.insert(address, byte);
    }
}

pub(crate) struct World {
    pub(crate) files: Files,
    key: FileKey,
    null: u64,
    pub(crate) watched: bool,
    pub(crate) memory: BTreeMap<u32, u8>,
}

impl World {
    pub(crate) fn new(length: u64) -> Self {
        let mut files = Files::default();
        let opening = Opening { access: Access { read: true, ..Access::WRITE }, share: Share::ALL, vanishes: false };
        let key = files.insert(FileToken(1), HostPath::new(Vec::new()).folded(), opening, length);
        World { files, key, null: 0, watched: false, memory: BTreeMap::new() }
    }

    pub(crate) fn words(&self, at: u32) -> u64 {
        let mut bytes = [0; 8];
        load(&self.memory, Va::new(at), &mut bytes);
        u64::from_le_bytes(bytes)
    }
}

impl sake_winapi::guest::Memory for World {
    fn load(&mut self, _: kome::ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        load(&self.memory, at, into);
        Ok(())
    }

    fn store(&mut self, _: kome::ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        store(&mut self.memory, at, bytes);
        Ok(())
    }

    fn writable(&mut self, _: kome::ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}

impl Seeking for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(self)
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        match handle.0 {
            FILE => Some(Object::File(self.key)),
            NUL => Some(Object::Null),
            _ => None,
        }
    }

    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    fn pipe_busy(&self, _: EndKey) -> bool {
        false
    }

    fn pipe_extent(&self, _: EndKey) -> Option<(u64, Result<u64, WinError>)> {
        None
    }

    fn pipe_seek(&mut self, _: EndKey, _: u64) {}

    fn pipe_sized(&mut self, _: EndKey) -> Result<(), Halt> {
        Ok(())
    }

    fn null_position(&mut self) -> &mut u64 {
        &mut self.null
    }
}
