//! epoll の引数と `struct epoll_event` の並び。

use sake_num::len64;
use crate::errno::Errno;

/// `EPOLL_CTL_ADD`・`DEL`・`MOD`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 足す。
    Add,
    /// 解く。
    Delete,
    /// 替える。
    Modify,
}

/// `epoll_ctl` の操作。
///
/// # 契約
/// - 後: 知らない番号は `None` @test(sake-linux-core epoll::tests::events_are_laid_out_as_linux_does)
#[must_use]
pub const fn change(number: u32) -> Option<Change> {
    match number {
        1 => Some(Change::Add),
        2 => Some(Change::Delete),
        3 => Some(Change::Modify),
        _ => None,
    }
}

/// `struct epoll_event` の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// x86 (i386 と x86-64): 詰めた 12 バイト。
    Packed,
    /// 他の 64 ビット: `data` を 8 の境に置く 16 バイト。
    Aligned,
}

/// `struct epoll_event` のバイト数。x86 では詰めて 12、他では `data` を 8 の境に置いて 16。
///
/// # 契約
/// - 後: 形で決まる @test(sake-linux-core epoll::tests::events_are_laid_out_as_linux_does)
#[must_use]
pub const fn size(shape: Shape) -> usize {
    match shape {
        Shape::Packed => 12,
        Shape::Aligned => 16,
    }
}

/// 起きたことと、呼んだ側の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// `EPOLL*` の旗。
    pub events: u32,
    /// 呼んだ側の値。
    pub data: u64,
}

/// `bytes` を `struct epoll_event` として読む。
///
/// # 契約
/// - 拒む: 長さが足りなければ EFAULT
/// - 後: 旗と値 @test(sake-linux-core epoll::tests::events_are_laid_out_as_linux_does)
pub fn read(bytes: &[u8], shape: Shape) -> Result<Event, Errno> {
    let data = bytes.get(..size(shape)).and_then(<[u8]>::last_chunk::<8>);
    match (bytes.first_chunk::<4>(), data) {
        (Some(events), Some(data)) => Ok(Event { events: u32::from_le_bytes(*events), data: u64::from_le_bytes(*data) }),
        (Some(_) | None, Some(_) | None) => Err(Errno::BadAddress),
    }
}

/// `event` を並びにする。
///
/// # 契約
/// - 後: 長さは [`size`] で、[`read`] で読み戻せる @test(sake-linux-core epoll::tests::events_are_laid_out_as_linux_does)
#[must_use]
pub fn write(Event { events, data }: Event, shape: Shape) -> Vec<u8> {
    let mut bytes = events.to_le_bytes().to_vec();
    bytes.resize(size(shape).saturating_sub(8), 0);
    bytes.extend_from_slice(&data.to_le_bytes());
    bytes
}

/// `epoll_wait` の `maxevents`。
///
/// # 契約
/// - 拒む: 正でないか、並びが `int` のバイト数を超えれば EINVAL
/// - 後: 返せる数 @test(sake-linux-core epoll::tests::events_are_laid_out_as_linux_does)
pub fn most(wanted: u32, shape: Shape) -> Result<usize, Errno> {
    let limit = i32::MAX.unsigned_abs().checked_div(u32::try_from(size(shape)).map_err(|_| Errno::Invalid)?).ok_or(Errno::Invalid)?;
    if wanted == 0 || wanted > limit { Err(Errno::Invalid) } else { usize::try_from(wanted).map_err(|_| Errno::Invalid) }
}

/// 標準入力の今の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// まだ何も届いていない。
    Nothing,
    /// 届いていて読んでいないバイトの数。
    Waiting(usize),
    /// 終わっている。
    Ended,
}

/// 標準入力に届いた量の覚え。epoll が、前に見た後に新しく届いたことを知る。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fed {
    /// 読み終えたバイト数。
    taken: u64,
    /// 知らせた所までのバイト数。
    told: u64,
    /// 今起きていることの旗。
    ready: u32,
}

/// `EPOLLIN | EPOLLRDNORM`。
const ARRIVED: u32 = 0x41;
/// `EPOLLHUP`。
const HUNG_UP: u32 = 0x10;

impl Fed {
    /// `count` バイトを読み終えた。
    ///
    /// # 契約
    /// - 後: 読んでいない分を数えても、知らせた量は変わらない @test(sake-linux-core epoll::tests::only_new_arrivals_are_told)
    pub fn take(&mut self, count: usize) {
        self.taken = self.taken.saturating_add(len64(count));
    }

    /// 今の様子 `standing` を覚えて、前に聞いた後に新しく起きた旗を返す (無ければ 0)。
    ///
    /// # 契約
    /// - 後: 届いた量が増えれば読める、初めて終われば HUP @test(sake-linux-core epoll::tests::only_new_arrivals_are_told)
    pub fn hear(&mut self, standing: Standing) -> u32 {
        let before = self.ready;
        match standing {
            Standing::Nothing => {
                self.ready = 0;
                0
            }
            Standing::Waiting(len) => {
                self.ready = ARRIVED;
                let total = self.taken.saturating_add(len64(len));
                if total > self.told {
                    self.told = total;
                    ARRIVED
                } else {
                    0
                }
            }
            Standing::Ended => {
                self.ready = HUNG_UP;
                HUNG_UP & !before
            }
        }
    }

    /// 最後に聞いた様子の、起きていることの旗。
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.ready
    }
}

#[cfg(test)]
mod tests;
