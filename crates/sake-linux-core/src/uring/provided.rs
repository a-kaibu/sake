//! 受け取り用のバッファの組 (`IORING_OP_PROVIDE_BUFFERS`)。組ごとに、渡された順に並べ、先頭から選ぶ。欄と扱いは
//! Linux 6.8 の `io_uring/kbuf.c` による。

use std::collections::VecDeque;

use sake_ordered::BTreeMap;

use super::entry::Entry;
use super::network::{Choice, Sending};
use super::operation::{Operation, Unprepared};
use super::transfer::{Buffer, Direction};
use crate::errno::Errno;

/// `IORING_OP_PROVIDE_BUFFERS`。
pub(super) const PROVIDE: u8 = 31;
/// `IORING_OP_REMOVE_BUFFERS`。
pub(super) const REMOVE: u8 = 32;
/// 一つの組の番号の数 (`MAX_BIDS_PER_BGID`)。
const MOST: u32 = 1 << 16;
/// 一つのバッファの最も長い長さ (`MAX_RW_COUNT`)。
const LONGEST: u32 = 0x7FFF_F000;
/// 利用者の番地の終わり。
const ADDRESSES: u64 = 1 << 63;
/// `IORING_CQE_F_BUFFER`。
const HAS_BUFFER: u8 = 1;

/// 組へ渡すバッファの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Provision {
    /// 組の番号。
    pub group: u16,
    /// 始めのバッファの番地。
    pub address: u64,
    /// 一つの長さ。
    pub length: u32,
    /// 数。
    pub count: u32,
    /// 始めのバッファの番号。
    pub first: u16,
}

/// 組の中身を変える要求。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 足す。
    Provide(Provision),
    /// 先頭から `count` 個まで取り除く。
    Remove {
        /// 組の番号。
        group: u16,
        /// 数。
        count: u32,
    },
}

/// 組の中の一つのバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offered {
    /// 番地。
    pub address: u64,
    /// 長さ。
    pub length: u32,
    /// 番号。
    pub id: u16,
}

impl Offered {
    /// このバッファを使った答えの旗。
    #[must_use]
    pub const fn flags(self) -> u32 {
        buffer_flags(self.id)
    }

    /// `wanted` バイトを頼む要求が使う長さ。0 はバッファの長さ。
    ///
    /// # 契約
    /// - 後: バッファの長さを超えない @test(sake-linux-core uring::tests::providing::groups_are_used_in_the_order_given)
    #[must_use]
    pub const fn fitted(self, wanted: u32) -> u32 {
        if wanted == 0 || wanted > self.length { self.length } else { wanted }
    }
}

/// 番号 `id` のバッファを使った答えの旗。
#[must_use]
pub const fn buffer_flags(id: u16) -> u32 {
    // (番号は旗の上の 16 ビット)
    let [low, high] = id.to_le_bytes();
    u32::from_le_bytes([HAS_BUFFER, 0, low, high])
}

/// 一つの輪の、バッファの組の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Groups(BTreeMap<u16, VecDeque<Offered>>);

impl Groups {
    /// 並びを組の末尾に足す。
    ///
    /// # 契約
    /// - 後: 番号と番地は順に並ぶ @test(sake-linux-core uring::tests::providing::groups_are_used_in_the_order_given)
    pub fn provide(&mut self, asked: Provision) {
        let buffers = self.0.entry(asked.group).or_default();
        let (mut address, mut id) = (asked.address, asked.first);
        for _ in 0..asked.count {
            buffers.push_back(Offered { address, length: asked.length.min(LONGEST), id });
            address = address.wrapping_add(asked.length.into());
            id = id.wrapping_add(1);
        }
    }

    /// 組の先頭から `count` 個まで取り除いて、その数を返す。
    ///
    /// # 契約
    /// - 拒む: 渡されたことの無い組は ENOENT
    /// - 後: 取り除いた数 @test(sake-linux-core uring::tests::providing::groups_are_used_in_the_order_given)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn remove(&mut self, group: u16, count: usize) -> Result<usize, Errno> {
        let buffers = self.0.get_mut(&group).ok_or(Errno::NoEntry)?;
        let removed = count.min(buffers.len());
        buffers.drain(..removed);
        Ok(removed)
    }

    /// 組の先頭のバッファを取り出す。組が無いか空なら `None`。
    pub fn take(&mut self, group: u16) -> Option<Offered> {
        self.0.get_mut(&group)?.pop_front()
    }

    /// 使わなかったバッファを、組の先頭に戻す。
    ///
    /// # 契約
    /// - 後: 次に取り出すのは戻したもの @test(sake-linux-core uring::tests::providing::groups_are_used_in_the_order_given)
    pub fn put_back(&mut self, group: u16, buffer: Offered) {
        self.0.entry(group).or_default().push_front(buffer);
    }
}

/// 選んだバッファで行う要求の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// read。
    Read,
    /// recv。`dont_wait` は `MSG_DONTWAIT`。
    Receive {
        /// 待たない。
        dont_wait: bool,
    },
}

/// これから組から選ぶ要求の、選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selecting {
    /// 組。
    pub group: u16,
    /// 頼んだ長さ。0 は選んだバッファの長さ。
    pub wanted: u32,
    /// 向き。
    pub used: Use,
}

impl Operation {
    /// 組から選ぶ要求なら、その選び方。
    ///
    /// # 契約
    /// - 後: 組から選ぶ読みと recv だけが `Some` @test(sake-linux-core uring::tests::providing::selecting_requests_take_the_chosen_buffer)
    #[must_use]
    pub const fn selecting(&self) -> Option<Selecting> {
        match *self {
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::Selected { group, length }, .. } => Some(Selecting { group, wanted: length, used: Use::Read }),
            Operation::Message { sending: Sending::Receive, choice: Choice::Group(group), length, manner, .. } => Some(Selecting { group, wanted: length, used: Use::Receive { dont_wait: manner.dont_wait } }),
            Operation::Transfer { .. } | Operation::Message { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } => None,
        }
    }

    /// 組 `group` のバッファ `buffer` を使って行う形。選ばない要求は変わらない。
    ///
    /// # 契約
    /// - 後: 番地はバッファ、長さは `Offered::fitted`。recv は使いかけとして持てる @test(sake-linux-core uring::tests::providing::selecting_requests_take_the_chosen_buffer)
    #[must_use]
    pub const fn with_buffer(self, buffer: Offered) -> Operation {
        match self {
            Operation::Transfer { direction, descriptor, offset, buffer: Buffer::Selected { group: _, length }, flags } => {
                let chosen = Buffer::One { address: buffer.address, length: buffer.fitted(length) };
                Operation::Transfer { direction, descriptor, offset, buffer: chosen, flags }
            }
            Operation::Message { sending, descriptor, address: _, length, flags, manner, choice: Choice::Group(group) } => {
                let held = Choice::Held { group, id: buffer.id };
                Operation::Message { sending, descriptor, address: buffer.address, length: buffer.fitted(length), flags, manner, choice: held }
            }
            Operation::Transfer { .. } | Operation::Message { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } => self,
        }
    }

    /// 選んだバッファを戻して待つ形。Linux と同じく、次に選ぶときの長さは、この長さを超えない。
    ///
    /// # 契約
    /// - 後: 選び方の長さは `length` @test(sake-linux-core uring::tests::providing::selecting_requests_take_the_chosen_buffer)
    #[must_use]
    pub const fn narrowed(self, length: BufferLength) -> Operation {
        match self {
            Operation::Transfer { direction, descriptor, offset, buffer: Buffer::Selected { group, length: _ }, flags } => Operation::Transfer { direction, descriptor, offset, buffer: Buffer::Selected { group, length: length.0 }, flags },
            Operation::Message { sending, descriptor, address, length: _, flags, manner, choice } => Operation::Message { sending, descriptor, address, length: length.0, flags, manner, choice },
            Operation::Transfer { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } => self,
        }
    }

    /// 使いかけのバッファを持つ要求の、答えの旗。持たなければ 0。
    ///
    /// # 契約
    /// - 後: 持つバッファの番号の旗 @test(sake-linux-core uring::tests::providing::selecting_requests_take_the_chosen_buffer)
    #[must_use]
    pub const fn held_flags(&self) -> u32 {
        match *self {
            Operation::Message { choice: Choice::Held { id, .. }, .. } => buffer_flags(id),
            Operation::Transfer { .. } | Operation::Message { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } => 0,
        }
    }
}

/// 選び直すときの長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferLength(pub u32);

/// 行ってみた後の、選んだバッファの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// 使い終えた。答えの旗で番号を知らせる。
    Used,
    /// 組の先頭に戻す。
    Returned,
    /// 移し終えた分があるので、要求が持ち続ける。
    Kept,
}

/// 行ってみた結果 (`Ok` は答え、`Err` は待つまでに移した長さ) の後の、バッファの扱い。
///
/// # 契約
/// - 後: 読みは終われば誤りでも使い、recv は移したときと `MSG_DONTWAIT` の EAGAIN だけ使う。待つなら、移した分があれば持つ
///   @test(sake-linux-core uring::tests::providing::a_buffer_is_used_only_when_linux_uses_it)
#[must_use]
pub const fn fate(used: Use, outcome: Result<i32, u32>) -> Fate {
    let again = Errno::Again.number().cast_signed().wrapping_neg();
    match (used, outcome) {
        (Use::Read, Ok(_)) => Fate::Used,
        (Use::Receive { dont_wait }, Ok(result)) => {
            if result > 0 || (dont_wait && result == again) { Fate::Used } else { Fate::Returned }
        }
        (Use::Read | Use::Receive { .. }, Err(0)) => Fate::Returned,
        (Use::Read | Use::Receive { .. }, Err(_)) => Fate::Kept,
    }
}

/// `IORING_OP_PROVIDE_BUFFERS` の欄を確かめる。`fd` は数、`off` は始めの番号、`buf_group` は組。
pub(super) fn provide(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.operation_flags != 0 || entry.file_index != 0 {
        return Err(Unprepared::Invalid);
    }
    let Ok(count @ 1..=MOST) = u32::try_from(entry.descriptor) else { return Err(Unprepared::Refused(Errno::ArgumentsTooLong)) };
    let size = u64::from(entry.length).checked_mul(count.into()).ok_or(Unprepared::Refused(Errno::Overflow))?;
    let end = entry.address.checked_add(size).ok_or(Unprepared::Refused(Errno::Overflow))?;
    if end > ADDRESSES {
        return Err(Unprepared::Refused(Errno::BadAddress));
    }
    let first = u16::try_from(entry.offset).map_err(|_| Unprepared::Refused(Errno::ArgumentsTooLong))?;
    if u32::from(first).saturating_add(count) > MOST {
        return Err(Unprepared::Invalid);
    }
    Ok(Operation::Buffers(Change::Provide(Provision { group: entry.buffer_index, address: entry.address, length: entry.length, count, first })))
}

/// `IORING_OP_REMOVE_BUFFERS` の欄を確かめる。`fd` は数。
pub(super) const fn removal(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.operation_flags != 0 || entry.address != 0 || entry.length != 0 || entry.offset != 0 || entry.file_index != 0 {
        return Err(Unprepared::Invalid);
    }
    let count = entry.descriptor.cast_unsigned();
    if count == 0 || count > MOST {
        return Err(Unprepared::Invalid);
    }
    Ok(Operation::Buffers(Change::Remove { group: entry.buffer_index, count }))
}
