//! ncrypt の性質の試験の道具。

use sake_winapi::args::{Capacity, Flags, FromArg};
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;

use super::keys::{create_persisted_key, finalize_key};
use super::objects::open_storage_provider;
use super::{Ncrypt, ObjectHandle};
pub(super) use crate::fixture::{OUT, refused};

/// 二つ目の名前を置く番地。
pub(super) const OTHER_NAME: u32 = 0x180;
/// 大きさの出力先。
pub(super) const RESULT: u32 = 0x50;
/// 入力の番地。
pub(super) const INPUT: u32 = 0x400;
/// 出力の番地。
pub(super) const OUTPUT: u32 = 0x600;
/// 大きさ 0。
pub(super) const NOTHING: Capacity = Capacity(0);

/// ゲストのメモリと ncrypt の状態。
pub(super) type World = crate::fixture::World<Ncrypt>;

impl World {
    /// 提供者を開き、そのハンドル。
    pub(super) fn provider(&mut self) -> ObjectHandle {
        let answer = open_storage_provider(self.view(), (HandleOut::from_arg(OUT), Va::new(0), Flags(0))).unwrap();
        assert_eq!(answer.value, 0);
        ObjectHandle(self.word(OUT))
    }

    /// `provider` に `algorithm` の名前の無い鍵を作って仕上げる。
    pub(super) fn key(&mut self, provider: ObjectHandle, algorithm: &str) -> ObjectHandle {
        let algorithm = self.name_to(OTHER_NAME, algorithm);
        let args = (provider, HandleOut::from_arg(OUT), algorithm, Va::new(0), Flags(0), Flags(0));
        let created = create_persisted_key(self.view(), args).unwrap();
        assert_eq!(created.value, 0);
        let key = ObjectHandle(self.word(OUT));
        assert_eq!(finalize_key(self.view(), (key, Flags(0))).unwrap().value, 0);
        key
    }
}
