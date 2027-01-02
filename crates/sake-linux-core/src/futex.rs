//! futex(2) の命令と、番地と旗の確かめと、待ちの列。

use sake_num::{Absent, Clamped as _, OrAbsent as _};

use crate::errno::Errno;

/// 同じプロセスの中だけで待つ旗 (FUTEX_PRIVATE_FLAG)。
const PRIVATE: u32 = 128;
/// 期限を実時間の時計で測る旗 (FUTEX_CLOCK_REALTIME)。
const REALTIME: u32 = 256;
const WAIT: u32 = 0;
const WAKE: u32 = 1;
const WAIT_BITSET: u32 = 9;
const WAKE_BITSET: u32 = 10;
const LOCK_PI2: u32 = 13;
const WAIT_REQUEUE_PI: u32 = 11;

/// `op` の頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// 待っているものを起こす。`private` なら、番地の中身を見ない。
    Wake {
        /// 同じプロセスの中の待ち手だけを起こすか。
        private: bool,
        /// 起こす相手の印。印の重ならない待ち手は起こさない。
        bitset: u32,
    },
    /// 番地の値が同じ間だけ待つ。
    Wait {
        /// 同じプロセスの中の起こし手だけを待つか。
        private: bool,
        /// 待ちの印。
        bitset: u32,
        /// 期限の欄の意味。
        deadline: Deadline,
    },
    /// 待ちの列の付け替えと、優先度を渡す鍵。
    Other,
}

/// 待つ命令の、期限の欄の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deadline {
    /// 今からの長さ (FUTEX_WAIT)。
    Length,
    /// 起動からの時計の時刻 (FUTEX_WAIT_BITSET)。
    Monotonic,
    /// 実時間の時計の時刻 (FUTEX_WAIT_BITSET と FUTEX_CLOCK_REALTIME)。
    Realtime,
}

/// 全ての印 (FUTEX_BITSET_MATCH_ANY)。印の無い命令の印。
const ANY: u32 = u32::MAX;

/// futex(2) の引数のうち、命令を決めるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 命令と旗。
    pub op: u32,
    /// WAIT_BITSET・WAKE_BITSET の見る印。
    pub bitset: u32,
}

/// futex(2) の命令の確かめ。印の無い命令の印は全て。
///
/// # 契約
/// - 拒む: 無い命令と、実時間の時計を測れない命令の旗は ENOSYS、印の 0 は EINVAL
/// - 後: 命令の表の通り @test(sake-linux-core futex::tests::operations_follow_the_table)
pub const fn operation(Asked { op, bitset }: Asked) -> Result<Operation, Errno> {
    let private = op & PRIVATE != 0;
    let command = op & !(PRIVATE | REALTIME);
    if op & REALTIME != 0 && !matches!(command, WAIT | WAIT_BITSET | WAIT_REQUEUE_PI | LOCK_PI2) {
        return Err(Errno::NoCall);
    }
    let clock = if op & REALTIME == 0 { Deadline::Monotonic } else { Deadline::Realtime };
    match command {
        WAKE_BITSET | WAIT_BITSET if bitset == 0 => Err(Errno::Invalid),
        WAKE => Ok(Operation::Wake { private, bitset: ANY }),
        WAKE_BITSET => Ok(Operation::Wake { private, bitset }),
        WAIT => Ok(Operation::Wait { private, bitset: ANY, deadline: Deadline::Length }),
        WAIT_BITSET => Ok(Operation::Wait { private, bitset, deadline: clock }),
        _ if command <= LOCK_PI2 => Ok(Operation::Other),
        _ => Err(Errno::NoCall),
    }
}

/// 待ちの列を分けるもの。`S` はアドレス空間の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope<S> {
    /// 同じプロセスの中だけの命令 (FUTEX_PRIVATE_FLAG)。
    Private(S),
    /// 旗の無い命令の、自分だけのメモリ。旗のある命令とは別の列になる。
    Space(S),
    /// 旗の無い命令の、写したプロセスと分け合うメモリ。分け合うもの (作った空間の通し番号と、その中の番号) で分ける。
    Object {
        /// 分け合うものを作ったアドレス空間の通し番号。
        maker: u32,
        /// その空間の中の番号。
        number: u32,
    },
    /// 旗の無い命令の、System V の共有メモリ。組の内容の番号で分け、番地は組の中の位置。
    Segment(u64),
    /// 旗の無い命令の、ファイルを映す所。内容を持つものの番号で分け、番地はファイルの中の位置。
    File(u32),
    /// 旗の無い命令の、利用者とカーネルが分け合う輪。輪と部分で分け、番地は部分の中の位置。
    Queue {
        /// 輪の番号。
        number: u64,
        /// 輪の中の部分。
        part: u32,
    },
}

/// 一つの待ちの列の鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key<S> {
    /// 列を分けるもの。
    pub scope: Scope<S>,
    /// 語の番地。
    pub address: u64,
}

/// 同じ列の待ち手を起こす順と、次に進めるスレッドを選ぶ順。Linux は優先度の高い順で、同じ優先度は待ち始めた順。優先度を替えた
/// プログラムも、スレッドを持つプログラムも、どの順も見うるので、決定的シミュレーション試験は順を種で替える。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// 待ち始めた順。
    #[default]
    Arrival,
    /// 種で選ぶ順。
    Shuffled(u64),
}

impl Order {
    /// `list` を、選んだ位置が先頭になるように回す。
    ///
    /// # 契約
    /// - 後: `list` を回したもの。待ち始めた順なら `list` のまま @test(sake-linux-core futex::tests::choosing_the_first_keeps_every_candidate)
    pub fn rotated<T>(&mut self, mut list: Vec<T>) -> Vec<T> {
        let first = self.choose(list.len()).min(list.len());
        list.rotate_left(first);
        list
    }

    /// `among` 個の候補から、次に起こすものの位置。
    ///
    /// # 契約
    /// - 後: `among` より小さい (`among` が 0 なら 0)。待ち始めた順なら 0 @test(sake-linux-core futex::tests::waking_takes_each_matching_waiter_once)
    pub fn choose(&mut self, among: usize) -> usize {
        match self {
            Order::Arrival => 0,
            Order::Shuffled(state) => {
                *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut mixed = *state;
                mixed = (mixed ^ mixed >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
                (mixed ^ mixed >> 31).checked_rem(u64::clamped(among)).map(usize::clamped).absent(Absent::DividedByZero, 0)
            }
        }
    }
}

/// 待つもの一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiter {
    /// 待つプロセスの番号。
    pub who: u32,
    /// 待ちの印。
    pub bitset: u32,
}

/// 起こす命令の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wake {
    /// 命令の `val`。符号つきの 1 より小さくても 1 人は起こす (Linux の `futex_wake`)。
    pub wanted: u32,
    /// 起こす相手の印。
    pub bitset: u32,
}

/// 列に並んでいるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry<S> {
    key: Key<S>,
    waiter: Waiter,
}

/// 全ての待ちの列。待ち手は番号で指し、一つの番号は一つの列だけに並ぶ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiters<S> {
    /// 待ち始めた順の待ち手。
    waiting: Vec<Entry<S>>,
}

impl<S> Default for Waiters<S> {
    fn default() -> Waiters<S> {
        Waiters { waiting: Vec::new() }
    }
}

impl<S: Copy + PartialEq> Waiters<S> {
    /// `waiter` を `key` の列の最後に並べる。
    ///
    /// # 契約
    /// - 後: `waiter` は `key` の列にだけ並ぶ @test(sake-linux-core futex::tests::waking_takes_each_matching_waiter_once)
    pub fn wait(&mut self, key: Key<S>, waiter: Waiter) {
        self.leave(waiter.who);
        self.waiting.push(Entry { key, waiter });
    }

    /// `who` がまだ並んでいるか。起こされるか抜けると偽。
    #[must_use]
    pub fn holds(&self, who: u32) -> bool {
        self.waiting.iter().any(|entry| entry.waiter.who == who)
    }

    /// `who` を列から抜く (期限・シグナル・終わり)。
    ///
    /// # 契約
    /// - 後: `who` は並んでいない @test(sake-linux-core futex::tests::waking_takes_each_matching_waiter_once)
    pub fn leave(&mut self, who: u32) {
        self.waiting.retain(|entry| entry.waiter.who != who);
    }

    /// `key` の列の、印が `wake` と重なる待ち手を `order` の順に起こし、起こした数を返す。
    ///
    /// # 契約
    /// - 後: 起こした数は、当たる待ち手の数と、`wanted` (1 より小さければ 1) の小さい方。起こした待ち手は並んでいない @test(sake-linux-core futex::tests::waking_takes_each_matching_waiter_once)
    pub fn wake(&mut self, key: Key<S>, wake: Wake, order: &mut Order) -> u32 {
        let limit = wake.wanted.cast_signed().max(1).cast_unsigned();
        let mut woken = 0_u32;
        while woken < limit {
            let mut found = Vec::new();
            for (at, entry) in self.waiting.iter().enumerate() {
                if entry.key == key && entry.waiter.bitset & wake.bitset != 0 {
                    found.push(at);
                }
            }
            let Some(at) = found.get(order.choose(found.len())) else { break };
            self.waiting.remove(*at);
            woken = woken.saturating_add(1);
        }
        woken
    }
}

#[cfg(test)]
mod tests;
