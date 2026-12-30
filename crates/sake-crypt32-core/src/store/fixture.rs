//! 開いたものを読む関数の性質の試験の道具。

use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};
use sake_winapi::word::Word;

use super::certs::{EnumCertificates, Waiting};
use super::{Opening, Store, View};
use crate::{fixture, signed};

/// 出力の番地。
pub(super) const OUTPUT: u32 = 0x1000;
/// 大きさの番地。
pub(super) const SIZE: u32 = 0x800;
/// CERT_CONTEXT を置く番地。
pub(super) const BLOCK: u32 = 0x4000;
/// 読み書きできる範囲の終わり。
const END: u32 = 0x8000;

/// ゲストのメモリと状態。
pub(super) struct World {
    memory: sake_ordered::BTreeMap<u32, u8>,
    pub(super) state: Store,
}

impl World {
    pub(super) fn new() -> World {
        World { memory: (0x10..END).map(|at| (at, 0)).collect(), state: Store::default() }
    }

    pub(super) fn view(&mut self) -> View<'_> {
        View { guest: Guest::sole(&mut self.memory), state: &mut self.state, word: Word::Narrow }
    }

    pub(super) fn word(&mut self, at: u32) -> u32 {
        let [word] = Guest::sole(&mut self.memory).words::<1>(Va::new(at)).unwrap();
        word
    }

    pub(super) fn put(&mut self, at: u32, value: u32) {
        Guest::sole(&mut self.memory).write(Va::new(at), &value.to_le_bytes()).unwrap();
    }

    /// 署名したファイルの PKCS#7 を `what` として開き、そのハンドル。
    pub(super) fn open(&mut self, what: Opening) -> u32 {
        let file = fixture::bytes("SIGNED");
        self.state.open(what, signed::embedded(&file).unwrap()).unwrap()
    }

    /// ヒープの頼みに `BLOCK` で答えて、証明書の関数を終わりまで進める。
    pub(super) fn finish<O>(&mut self, mut flow: Step<Heap, Waiting>) -> Answer
    where
        O: for<'a> Operation<State<'a> = View<'a>, Ask = Heap, Next = Waiting>,
    {
        loop {
            let (ask, next) = match flow {
                Step::Done(answer) => return answer,
                Step::Ask(ask, next) => (ask, next),
            };
            let reply = match ask {
                Heap::Take(_) => Heaped::Block(Some(BLOCK)),
                Heap::Free(_) | Heap::Size(_) | Heap::Resize { .. } => Heaped::Freed(true),
            };
            flow = O::resume(self.view(), next, reply).unwrap();
        }
    }

    /// 入れ物 `store` の最初の証明書の CERT_CONTEXT。
    pub(super) fn first(&mut self, store: u32) -> u32 {
        let flow = EnumCertificates::start(self.view(), (Va::new(store), Va::new(0))).unwrap();
        self.finish::<EnumCertificates>(flow).value
    }
}
