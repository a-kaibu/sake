//! ソケットごとの network event の記録 (`WSAEventSelect`・`WSAEnumNetworkEvents`)。
//!
//! Windows 実機 (guest/wsaselect.golden) で測った規則: 記録は選び方と無関係にソケットに付き、選び直しはイベントと
//! 種類だけを変える。
//! - データの到着と、待ち受けの接続の到着は、毎回 FD_READ・FD_ACCEPT を記録する。recv と accept はその記録を消し、
//!   残りがあれば記録し直す。
//! - FD_CONNECT・FD_CLOSE は一度だけ。FD_WRITE は初めて書けるようになったときに一度と、send が WSAEWOULDBLOCK を
//!   返した後にもう一度。
//! - イベントの合図は、記録に無かった種類が加わったときと、記録のある種類を選んだとき。
//! - `WSAEnumNetworkEvents` は、選んでいる種類の記録だけを返して消す。

use kome::{ObjectId, ProcessId};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 記録する種類の数 (FD_READ から FD_CLOSE)。
pub const KINDS: usize = 6;

/// network event の一つ。番号は `WSANETWORKEVENTS` の iErrorCode の添字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// FD_READ。
    Read,
    /// FD_WRITE。
    Write,
    /// FD_OOB (機械の中の通信では起きない)。
    Urgent,
    /// FD_ACCEPT。
    Accept,
    /// FD_CONNECT。
    Connect,
    /// FD_CLOSE。
    Close,
}

impl Kind {
    /// 全ての種類。
    pub const ALL: [Kind; KINDS] = [Kind::Read, Kind::Write, Kind::Urgent, Kind::Accept, Kind::Connect, Kind::Close];

    /// エラー番号の欄の添字。
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Kind::Read => 0,
            Kind::Write => 1,
            Kind::Urgent => 2,
            Kind::Accept => 3,
            Kind::Connect => 4,
            Kind::Close => 5,
        }
    }

    /// FD_ の旗。
    #[must_use]
    pub const fn bit(self) -> u32 {
        match self {
            Kind::Read => 1,
            Kind::Write => 2,
            Kind::Urgent => 4,
            Kind::Accept => 8,
            Kind::Connect => 16,
            Kind::Close => 32,
        }
    }
}

/// 合図する先のイベント (呼んだプロセスと kome の物)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// 持つプロセス。
    pub process: ProcessId,
    /// イベントの物。
    pub object: ObjectId,
}

/// `WSAEventSelect` の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Selection {
    /// 合図するイベント。
    pub target: Target,
    /// 選んだ種類の旗。
    pub mask: u32,
}

/// 取り出した記録。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// 記録した種類の旗。
    pub events: u32,
    /// 種類ごとのエラー番号。
    pub codes: [u32; KINDS],
}

/// ソケットを一度見て分かること。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// 読むのを待つ量 (TCP のバイト、UDP の伝文、待ち受けの接続)。
    pub waiting: usize,
    /// 待ち受けている。
    pub listening: bool,
    /// 書ける。
    pub writable: bool,
    /// `connect` の結果が出ていれば、そのエラー番号。
    pub connected: Option<u32>,
    /// 相手が閉じたか接続が壊れていれば、そのエラー番号。
    pub closed: Option<u32>,
}

/// ソケット一つの記録。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Record {
    selection: Option<Selection>,
    active: u32,
    codes: [u32; KINDS],
    /// 前に見た、読むのを待つ量。
    seen: usize,
    /// FD_WRITE を記録した (send が詰まるまで記録しない)。
    wrote: bool,
    /// FD_CLOSE を記録した。
    closed: bool,
    /// `connect` して、FD_CONNECT をまだ記録していない。
    dialing: bool,
}

impl Record {
    /// 今の選び方。
    #[must_use]
    pub const fn selection(&self) -> Option<Selection> {
        self.selection
    }

    /// 記録している種類。
    #[must_use]
    pub const fn active(&self) -> u32 {
        self.active
    }

    /// `connect` を始めた。結果が出たら FD_CONNECT を記録する。
    pub const fn dial(&mut self) {
        self.dialing = true;
    }

    /// FD_CONNECT を待っている。
    #[must_use]
    pub const fn dialing(&self) -> bool {
        self.dialing
    }

    /// `kind` を記録する。選んでいる種類が新しく加わったら、合図する先を返す。
    fn put(&mut self, kind: Kind, code: u32) -> Option<Target> {
        let fresh = self.active & kind.bit() == 0;
        self.active |= kind.bit();
        if let Some(slot) = self.codes.get_mut(kind.index()) {
            *slot = code;
        }
        self.selection.filter(|selection| fresh && selection.mask & kind.bit() != 0).map(|selection| selection.target)
    }

    /// ソケットを見て、起きたことを記録する。返すのは合図する先。
    ///
    /// # 契約
    /// - 後: 返すのは選んでいる種類が新しく加わったときだけ @test(sake-net-core winsock::network::tests::only_new_selected_events_signal)
    pub fn observe(&mut self, facts: Facts) -> Option<Target> {
        let mut signal = None;
        if facts.waiting > self.seen {
            let kind = if facts.listening { Kind::Accept } else { Kind::Read };
            signal = signal.or(self.put(kind, 0));
        }
        self.seen = facts.waiting;
        if let (true, Some(code)) = (self.dialing, facts.connected) {
            self.dialing = false;
            signal = signal.or(self.put(Kind::Connect, code));
        }
        if facts.writable && !self.wrote {
            self.wrote = true;
            signal = signal.or(self.put(Kind::Write, 0));
        }
        if let (false, Some(code)) = (self.closed, facts.closed) {
            self.closed = true;
            signal = signal.or(self.put(Kind::Close, code));
        }
        signal
    }

    /// `recv` か `recvfrom` が読んだ (MSG_PEEK を含む)。残りがあれば FD_READ を記録し直す。
    pub fn read(&mut self, left: usize) -> Option<Target> {
        self.active &= !Kind::Read.bit();
        self.seen = left;
        if left == 0 { None } else { self.put(Kind::Read, 0) }
    }

    /// `accept` が一つ受け付けた。残りがあれば FD_ACCEPT を記録し直す。
    pub fn accepted(&mut self, left: usize) -> Option<Target> {
        self.active &= !Kind::Accept.bit();
        self.seen = left;
        if left == 0 { None } else { self.put(Kind::Accept, 0) }
    }

    /// `send` が WSAEWOULDBLOCK を返した。次に書けるようになれば FD_WRITE を記録する。
    pub const fn blocked(&mut self) {
        self.active &= !Kind::Write.bit();
        self.wrote = false;
    }

    /// 選び方を替える。選んだ種類の記録があれば、合図する先を返す。
    pub fn select(&mut self, selection: Option<Selection>) -> Option<Target> {
        self.selection = selection;
        selection.filter(|selection| selection.mask & self.active != 0).map(|selection| selection.target)
    }

    /// 選んでいる種類の記録を取り出す。
    ///
    /// # 契約
    /// - 後: 選んでいない種類の記録は残る @test(sake-net-core winsock::network::tests::taking_leaves_what_was_not_selected)
    pub fn take(&mut self) -> Taken {
        let events = self.selection.map(|selection| selection.mask).absent(Absent::Omitted, 0) & self.active;
        self.active &= !events;
        Taken { events, codes: self.codes }
    }

    /// 受け付けたソケットの記録: 待ち受けの選び方を引き継ぐ。
    #[must_use]
    pub fn child(&self) -> Record {
        Record { selection: self.selection, ..Record::default() }
    }
}
