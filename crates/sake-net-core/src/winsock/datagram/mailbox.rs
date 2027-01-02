//! データグラムの受け箱。

use std::collections::VecDeque;
use sake_save::Save;
use crate::inet::Endpoint;
use crate::local::Shut;
use super::{EMPTIES, FAILURES, ROOM};

/// 受け口に並ぶもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Entry {
    /// 届いた伝文。
    Data {
        /// 送り手。
        from: Endpoint,
        /// 中身。
        bytes: Vec<u8>,
    },
    /// 送った伝文が届かなかった。
    Failed {
        /// 送った宛先。
        to: Endpoint,
    },
}

/// 送った伝文が届かなかった知らせを受け口に並べるか (`SIO_UDP_CONNRESET`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Unreachables {
    /// 並べる (作ったとき)。
    #[default]
    Told,
    /// 並べない。
    Ignored,
}

/// UDP のソケット一つの受け口。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct Mailbox {
    /// `connect` で決めた相手。
    pub(super) peer: Option<Endpoint>,
    pub(super) queue: VecDeque<Entry>,
    /// 閉じた向き。
    pub(super) shut: Shut,
    /// 最後の `connect` が失敗した (`select` の例外の集合に入る)。
    pub(super) refused: bool,
    /// 機械の外へ送ったことがある (返事が来うる)。
    pub(super) outside: bool,
    /// 届かなかった知らせを受けるか。
    pub(super) unreachables: Unreachables,
}

impl Mailbox {
    /// 読んでいない中身の長さの合計。
    pub(super) fn held(&self) -> usize {
        self.queue.iter().fold(0, |held, entry| match entry {
            Entry::Data { bytes, .. } => held.saturating_add(bytes.len()),
            Entry::Failed { .. } => held,
        })
    }

    pub(super) fn count(&self, counted: impl Fn(&Entry) -> bool) -> usize {
        self.queue.iter().filter(|entry| counted(entry)).count()
    }

    /// 伝文を積む。入らなければ捨てる。
    pub(in crate::winsock) fn deliver(&mut self, from: Endpoint, data: &[u8]) {
        let empties = self.count(|entry| matches!(entry, Entry::Data { bytes, .. } if bytes.is_empty()));
        if self.peer.is_none_or(|peer| peer == from) && self.held() < ROOM && empties < EMPTIES {
            self.queue.push_back(Entry::Data { from, bytes: data.to_vec() });
        }
    }

    /// `to` へ送った伝文が届かなかった。
    pub(super) fn fail(&mut self, to: Endpoint) {
        let room = self.count(|entry| matches!(entry, Entry::Failed { .. })) < FAILURES;
        if self.unreachables == Unreachables::Told && room {
            self.queue.push_back(Entry::Failed { to });
        }
    }

    /// 外へ送った伝文が届かなかった。知らせは `connect` した相手についてだけ受ける。
    pub(in crate::winsock) fn bounced(&mut self) {
        if let Some(peer) = self.peer {
            self.fail(peer);
        }
    }

    /// 外からの返事が来うるか。
    pub(in crate::winsock) const fn awaits_outside(&self) -> bool {
        self.outside
    }

    /// 受け口に並ぶ伝文と知らせの数。
    pub(in crate::winsock) fn waiting(&self) -> usize {
        self.queue.len()
    }

    /// `FIONREAD` の答え。[`ROOM`] を超える分は数えない。空の伝文か知らせだけがあれば 1。
    pub(super) fn available(&self) -> usize {
        match self.held() {
            0 => usize::from(!self.queue.is_empty()),
            held => held.min(ROOM),
        }
    }
}
