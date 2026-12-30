//! bcrypt の性質の試験の道具。

use sake_winapi::args::{Capacity, Flags, FromArg};
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, PaddingAt};
use sake_winapi::step::{Operation, Step};

use super::calls::{AlgorithmHandle, Bcrypt, OpenAlgorithmProvider};
pub(super) use crate::fixture::{OUT, refused};

/// ゲストのメモリと bcrypt の状態。
pub(super) type World = crate::fixture::World<Bcrypt>;

impl World {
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
