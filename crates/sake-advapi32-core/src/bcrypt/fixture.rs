//! bcrypt の性質の試験が使う、ゲストのメモリと状態。

use sake_winapi::args::{Flags, Capacity};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{HandleOut, PaddingAt};
use sake_winapi::step::{Halt, Operation, Step};

use super::calls::{AlgorithmHandle, Bcrypt, OpenAlgorithmProvider, View};

/// 名前を置く番地。
pub(super) const NAME: u32 = 0x100;
/// ハンドルの出力先。
pub(super) const OUT: u32 = 0x40;
/// 読み書きできる範囲の終わり。
pub(super) const END: u32 = 0x1000;

/// ゲストのメモリと bcrypt の状態。
pub(super) struct World {
    pub(super) memory: sake_ordered::BTreeMap<u32, u8>,
    pub(super) state: Bcrypt,
}

impl World {
    pub(super) fn new() -> World {
        World { memory: (0x10..END).map(|at| (at, 0)).collect(), state: Bcrypt::default() }
    }

    pub(super) fn view(&mut self) -> View<'_> {
        View { guest: Guest::sole(&mut self.memory), state: &mut self.state }
    }

    pub(super) fn put(&mut self, at: u32, bytes: &[u8]) {
        Guest::sole(&mut self.memory).write(Va::new(at), bytes).unwrap();
    }

    pub(super) fn word(&mut self, at: u32) -> u32 {
        u32::from_le_bytes(Guest::sole(&mut self.memory).read::<4>(Va::new(at)).unwrap())
    }

    pub(super) fn bytes(&mut self, at: u32, len: u32) -> Vec<u8> {
        Guest::sole(&mut self.memory).read_vec(Va::new(at), sake_num::host_len(len)).unwrap()
    }

    /// `name` を [`NAME`] に UTF-16 で置く。
    pub(super) fn name(&mut self, name: &str) -> Va {
        let bytes: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        self.put(NAME, &bytes);
        Va::new(NAME)
    }

    /// `algorithm` の提供者を開き、そのハンドル。
    pub(super) fn open(&mut self, algorithm: &str, flags: u32) -> AlgorithmHandle {
        let name = self.name(algorithm);
        let args = (HandleOut::from_arg(OUT), name, Va::new(0), Flags(flags));
        let flow = OpenAlgorithmProvider::start(self.view(), args).unwrap();
        assert!(matches!(flow, Step::Ask(..)), "{algorithm}");
        AlgorithmHandle(self.word(OUT))
    }
}

/// 値がまだ無い番地を指す引数。
pub(super) const fn none() -> (PaddingAt, Va, Capacity) {
    (PaddingAt::narrow(Va::new(0)), Va::new(0), Capacity(0))
}

/// 扱わない使い方で止まったか。
pub(super) fn refused<T>(done: &Result<T, Halt>) -> bool {
    matches!(done, Err(Halt::Refused(_)))
}

use sake_winapi::args::FromArg;
