//! 見る記述子の指すものと、そこで起きていること。

use sake_files::Ready;
use sake_linux_core::select::Sets;

use crate::input::Arrival;

/// `POLLIN`。
const IN: u16 = 1;
/// `POLLOUT`。
const OUT: u16 = 4;
/// 読める (POLLIN と POLLRDNORM)。
pub(super) const READABLE: u16 = 0x41;
/// 書ける (POLLOUT と POLLWRNORM)。
const WRITABLE: u16 = 0x104;
/// `POLLRDHUP`。
const PEER_SHUT: u16 = 0x2000;
/// 優先の帯に書ける (POLLWRBAND)。
const BANDED: u16 = 0x200;
/// `POLLPRI`。
const PRIORITY: u16 = 0x2;
/// 相手が閉じた (POLLHUP)。
const HUNG_UP: u16 = 0x10;
/// 読む側の無いパイプ (POLLERR)。
const FAILED: u16 = 0x8;
/// 開いていない記述子 (POLLNVAL)。
const NOT_OPEN: u16 = 0x20;

/// 見る記述子の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Watched {
    pub(super) seen: Seen,
    /// 待つこと。
    pub(super) events: u16,
    /// `select` なら、入っている集合。
    pub(super) selected: Option<Sets>,
}

impl Watched {
    /// 起きたことがあるか。`select` は、入っている集合を満たすことだけを数える。
    ///
    /// # 契約
    /// - 後: `poll` は起きたことの旗があるか、`select` は満たした集合があるか @test(select_waits_like_linux)
    pub(super) const fn woken(self, arrival: Arrival) -> bool {
        let returned = self.seen.returned(self.events, arrival);
        match self.selected {
            None => returned != 0,
            Some(sets) => sets.answered(returned).any(),
        }
    }
}

/// 待つ記述子の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Asking {
    pub(super) fd: i32,
    /// 待つこと。
    pub(super) events: u16,
    /// `select` なら、入っている集合。
    pub(super) selected: Option<Sets>,
}

/// 見る記述子の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::calls) enum Seen {
    /// 見ない (負の記述子)。
    Skipped,
    /// 開いていない記述子。
    Closed,
    /// 標準入力。
    Input,
    /// 数を数える口。
    Counter(Ready),
    /// いつも書ける、標準出力か標準エラー。
    Output,
    /// ファイルか、ゲストの作ったパイプ。
    File(Ready),
}

impl Seen {
    /// 起きていること。`events` は待つこと、`arrival` は標準入力の様子。
    ///
    /// # 契約
    /// - 後: 負の記述子なら無し、開いていなければ NVAL、書けるなら待つうちの書ける旗、読めるなら待つうちの読める旗、書く側が無ければ HUP、読む側が無ければ ERR @test(polling_matches_linux) @test(files_match_linux)
    pub(in crate::calls) const fn returned(self, events: u16, arrival: Arrival) -> u16 {
        match self {
            Seen::Skipped => 0,
            Seen::Closed => NOT_OPEN,
            Seen::Output => events & WRITABLE,
            Seen::Input => match arrival {
                Arrival::Bytes => events & READABLE,
                Arrival::Ended => HUNG_UP,
                Arrival::Nothing => 0,
            },
            // (数を数える口は、POLLIN と POLLOUT だけで、並の帯の印は立たない)
            Seen::Counter(ready) => (if ready.read { events & IN } else { 0 }) | (if ready.write { events & OUT } else { 0 }),
            Seen::File(ready) => {
                let read = if ready.read { events & READABLE } else { 0 };
                let write = if ready.write { events & WRITABLE } else { 0 } | if ready.banded { events & BANDED } else { 0 };
                read | write | if ready.ended { HUNG_UP } else { 0 } | if ready.unread { FAILED } else { 0 } | if ready.shut { events & PEER_SHUT } else { 0 } | if ready.urgent { events & PRIORITY } else { 0 }
            }
        }
    }
}

/// epoll の知らせる旗。`counter` は数える口か。
///
/// # 契約
/// - 後: 全てを待つ `poll` の答えと同じ @test(processes_behave_like_linux)
pub(in crate::calls) const fn happened(ready: Ready, counter: bool) -> u32 {
    let seen = if counter { Seen::Counter(ready) } else { Seen::File(ready) };
    let [low, high] = seen.returned(u16::MAX, Arrival::Nothing).to_le_bytes();
    u32::from_le_bytes([low, high, 0, 0])
}
