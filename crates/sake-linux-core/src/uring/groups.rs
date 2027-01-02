//! 一つの輪の、バッファの組の全て。並べて渡す組 (`PROVIDE_BUFFERS`) と、ゲストのメモリの輪から選ぶ組
//! (`REGISTER_PBUF_RING`)。扱いは Linux 6.8 の `io_uring/kbuf.c` による。

use sake_num::{Absent, OrAbsent as _};
use std::collections::VecDeque;

use sake_ordered::BTreeMap;

use super::pbuf::Asking;
use super::provided::{Fate, Provision};
use crate::errno::Errno;

/// 一つのバッファの最も長い長さ (`MAX_RW_COUNT`)。
const LONGEST: u32 = 0x7FFF_F000;
/// `IORING_CQE_F_BUFFER`。
const HAS_BUFFER: u8 = 1;
/// この番号より小さい組は、一つでも組を作ると全て在る (`BGID_ARRAY`)。
const ARRAY: u16 = 64;
/// 輪の一つの要素 (`struct io_uring_buf`) の大きさ。
pub const ELEMENT_BYTES: u32 = 16;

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
    /// 輪の要素 (`struct io_uring_buf`) の示すバッファ。
    ///
    /// # 契約
    /// - 後: 番地・長さ・番号の欄 @test(sake-linux-core uring::tests::rings::ring_groups_follow_the_head)
    #[must_use]
    pub const fn read(element: &[u8; 16]) -> Offered {
        let [a, b, c, d, e, f, g, h, i, j, k, l, low, high, _, _] = *element;
        Offered { address: u64::from_le_bytes([a, b, c, d, e, f, g, h]), length: u32::from_le_bytes([i, j, k, l]), id: u16::from_le_bytes([low, high]) }
    }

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

/// ゲストのメモリの輪から選ぶ組の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// 次に選ぶ要素の番号。
    pub head: u16,
    /// 要素の番号の覆い (要素の数 - 1)。
    pub mask: u16,
}

impl Mapping {
    /// 末尾が `tail` の輪の、次に選ぶ要素の位置 (バイト)。空なら `None`。
    ///
    /// # 契約
    /// - 後: 先頭の要素の位置 @test(sake-linux-core uring::tests::rings::ring_groups_follow_the_head)
    #[must_use]
    pub fn next(self, tail: u16) -> Option<u32> {
        (tail != self.head).then(|| u32::from(self.head & self.mask).wrapping_mul(ELEMENT_BYTES))
    }
}

/// 一つの組。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Group {
    /// 渡された順の並び。
    Listed(VecDeque<Offered>),
    /// ゲストのメモリの輪。
    Mapped(Mapping),
}

/// 一つの輪の、バッファの組の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Groups {
    held: BTreeMap<u16, Group>,
    /// `ARRAY` より小さい番号の組が全て在る。
    array: bool,
    /// 解いた輪の組の、次の要素の番号。`ARRAY` より小さい組は作り直しても続きから選ぶ (6.8 の組の並びは消えない)。
    heads: BTreeMap<u16, u16>,
}

impl Groups {
    /// 組が在るか。
    fn present(&self, group: u16) -> bool {
        self.held.contains_key(&group) || (self.array && group < ARRAY)
    }

    /// 番号の小さい組を使い始める。
    const fn open(&mut self, group: u16) {
        self.array |= group < ARRAY;
    }

    /// 並びを組の末尾に足す。
    ///
    /// # 契約
    /// - 拒む: 輪の組には足せず EINVAL
    /// - 後: 番号と番地は順に並ぶ @test(sake-linux-core uring::tests::providing::groups_are_used_in_the_order_given)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn provide(&mut self, asked: Provision) -> Result<(), Errno> {
        self.open(asked.group);
        let Group::Listed(buffers) = self.held.entry(asked.group).or_insert_with(|| Group::Listed(VecDeque::new())) else { return Err(Errno::Invalid) };
        let (mut address, mut id) = (asked.address, asked.first);
        for _ in 0..asked.count {
            buffers.push_back(Offered { address, length: asked.length.min(LONGEST), id });
            address = address.wrapping_add(asked.length.into());
            id = id.wrapping_add(1);
        }
        Ok(())
    }

    /// 組の先頭から `count` 個まで取り除いて、その数を返す。
    ///
    /// # 契約
    /// - 拒む: 無い組は ENOENT、輪の組は EINVAL
    /// - 後: 取り除いた数 @test(sake-linux-core uring::tests::providing::groups_are_used_in_the_order_given)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn remove(&mut self, group: u16, count: usize) -> Result<usize, Errno> {
        if !self.present(group) {
            return Err(Errno::NoEntry);
        }
        match self.held.get_mut(&group) {
            Some(Group::Listed(buffers)) => {
                let removed = count.min(buffers.len());
                buffers.drain(..removed);
                Ok(removed)
            }
            Some(Group::Mapped(_)) => Err(Errno::Invalid),
            None => Ok(0),
        }
    }

    /// 並びの組の先頭のバッファを取り出す。輪の組と、空の組は `None`。
    pub fn take(&mut self, group: u16) -> Option<Offered> {
        match self.held.get_mut(&group)? {
            Group::Listed(buffers) => buffers.pop_front(),
            Group::Mapped(_) => None,
        }
    }

    /// 輪の組なら、その様子。
    #[must_use]
    pub fn mapping(&self, group: u16) -> Option<Mapping> {
        match self.held.get(&group)? {
            Group::Mapped(mapping) => Some(*mapping),
            Group::Listed(_) => None,
        }
    }

    /// 選んだバッファ `buffer` を、行ってみた後の扱い `fate` のとおりにする。
    ///
    /// # 契約
    /// - 後: 戻すなら次に選ぶのは同じもの。他は次のもの @test(sake-linux-core uring::tests::rings::ring_groups_follow_the_head)
    pub fn settle(&mut self, group: u16, buffer: Offered, fate: Fate) {
        match self.held.get_mut(&group) {
            Some(Group::Mapped(mapping)) => {
                if fate != Fate::Returned {
                    mapping.head = mapping.head.wrapping_add(1);
                }
            }
            Some(Group::Listed(buffers)) if fate == Fate::Returned => buffers.push_front(buffer),
            Some(Group::Listed(_)) | None => {}
        }
    }

    /// `group` に輪を登録できるか。
    ///
    /// # 契約
    /// - 拒む: 輪の組か、空でない組は EEXIST
    /// - 後: 他は登録できる @test(sake-linux-core uring::tests::rings::ring_groups_follow_the_head)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn registrable(&mut self, group: u16) -> Result<(), Errno> {
        self.open(group);
        match self.held.get(&group) {
            Some(Group::Listed(buffers)) if buffers.is_empty() => Ok(()),
            Some(Group::Listed(_) | Group::Mapped(_)) => Err(Errno::Exists),
            None => Ok(()),
        }
    }

    /// 頼まれた組を輪の組にする。[`Groups::registrable`] の後で呼ぶ。
    pub fn map(&mut self, Asking { group, entries, backing: _ }: Asking) {
        let head = self.heads.get(&group).copied().absent(Absent::NotFound, 0);
        self.held.insert(group, Group::Mapped(Mapping { head, mask: entries.wrapping_sub(1) }));
    }

    /// 輪の組の登録を解く。番号の小さい組は、空の並びの組として残る。
    ///
    /// # 契約
    /// - 拒む: 無い組は ENOENT、並びの組は EINVAL
    /// - 後: 輪の組は無い @test(sake-linux-core uring::tests::rings::ring_groups_follow_the_head)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn unmap(&mut self, group: u16) -> Result<(), Errno> {
        let head = self.head(group)?;
        if group < ARRAY {
            self.heads.insert(group, head);
        }
        self.held.remove(&group);
        Ok(())
    }

    /// 輪の組の、次に選ぶ要素の番号 (`IORING_REGISTER_PBUF_STATUS`)。
    ///
    /// # 契約
    /// - 拒む: 無い組は ENOENT、並びの組は EINVAL
    /// - 後: 使い終えた数 @test(sake-linux-core uring::tests::rings::ring_groups_follow_the_head)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn head(&self, group: u16) -> Result<u16, Errno> {
        if !self.present(group) {
            return Err(Errno::NoEntry);
        }
        self.mapping(group).map(|mapping| mapping.head).ok_or(Errno::Invalid)
    }
}
