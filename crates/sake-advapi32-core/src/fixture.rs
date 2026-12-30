//! bcrypt と ncrypt の性質の試験が使う、ゲストのメモリと状態。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::cng_guest::Borrowed;

/// ハンドルの出力先。
pub(crate) const OUT: u32 = 0x40;
/// 名前を置く番地。
pub(crate) const NAME: u32 = 0x100;
/// 読み書きできる範囲の終わり。
pub(crate) const END: u32 = 0x1400;

/// ゲストのメモリと状態 `S`。
pub(crate) struct World<S> {
    pub(crate) memory: sake_ordered::BTreeMap<u32, u8>,
    pub(crate) state: S,
}

impl<S: Default> World<S> {
    pub(crate) fn new() -> Self {
        World { memory: (0x10..END).map(|at| (at, 0)).collect(), state: S::default() }
    }

    pub(crate) fn view(&mut self) -> Borrowed<'_, S> {
        Borrowed { guest: Guest::sole(&mut self.memory), state: &mut self.state }
    }

    pub(crate) fn put(&mut self, at: u32, bytes: &[u8]) {
        Guest::sole(&mut self.memory).write(Va::new(at), bytes).unwrap();
    }

    pub(crate) fn word(&mut self, at: u32) -> u32 {
        u32::from_le_bytes(Guest::sole(&mut self.memory).read::<4>(Va::new(at)).unwrap())
    }

    pub(crate) fn bytes(&mut self, at: u32, len: u32) -> Vec<u8> {
        Guest::sole(&mut self.memory).read_vec(Va::new(at), sake_num::host_len(len)).unwrap()
    }

    /// `name` を `at` に UTF-16 で置く。
    pub(crate) fn name_to(&mut self, at: u32, name: &str) -> Va {
        let bytes: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        self.put(at, &bytes);
        Va::new(at)
    }

    /// `name` を [`NAME`] に置く。
    pub(crate) fn name(&mut self, name: &str) -> Va {
        self.name_to(NAME, name)
    }
}

/// 扱わない使い方で止まったか。
pub(crate) fn refused<T>(done: &Result<T, Halt>) -> bool {
    matches!(done, Err(Halt::Refused(_)))
}
