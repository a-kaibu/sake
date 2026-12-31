//! COM の区画を作り、返すことをホストに頼む。

use kome::ObjectId;
use sake_save::Save;
use sake_winapi::step::{Answer, Ask, Step};

use crate::object::{Face, Kind};

/// ホストに頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Com {
    /// 種類と面の仮想関数の表を持つ COM の区画を作り、番地を返す。
    New(Kind, Face),
    /// 番地の COM の区画を返す。
    Free(u32),
    /// イベントの参照を放す。
    Release(ObjectId),
}

impl Ask for Com {
    /// `New` は作った番地、他は 0。
    type Reply = u32;
}

/// 返す区画などの残り。尽きれば戻り値 0。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Freeing {
    /// 残りの頼み (後ろから使う)。
    rest: Vec<Release>,
}

/// 放す物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Release {
    /// 番地の COM の区画。
    Face(u32),
    /// イベントの参照。
    Event(ObjectId),
}

impl Freeing {
    /// `rest` を順に放す。
    #[must_use]
    pub(super) fn new(mut rest: Vec<Release>) -> Freeing {
        rest.reverse();
        Freeing { rest }
    }

    /// 次の頼み。無ければ戻り値 0。
    #[must_use]
    pub(super) fn step<N>(mut self, next: impl FnOnce(Freeing) -> N) -> Step<Com, N> {
        match self.rest.pop() {
            Some(Release::Face(address)) => Step::Ask(Com::Free(address), next(self)),
            Some(Release::Event(event)) => Step::Ask(Com::Release(event), next(self)),
            None => Step::Done(Answer::new(0)),
        }
    }
}
