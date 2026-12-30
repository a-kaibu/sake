//! 作った流れと、その中身の記録。

use sake_core::end::Broken;
use sake_ole32_core::refs::{Released, added, released};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::step::Halt;

use super::Cursor;
use crate::cases::ShlwapiCase;

/// 流れの中身 (Clone と分け合う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Data {
    /// ヒープのブロック。
    pub(super) block: u32,
    /// ブロックの大きさ。
    pub(super) capacity: u32,
    /// 中身の長さ。
    pub(super) length: u32,
    /// 分け合う流れの数。
    sharers: u32,
}

impl Data {
    /// まだどの流れも持たない中身。
    pub(super) const fn unshared(block: u32, capacity: u32, length: u32) -> Self {
        Self { block, capacity, length, sharers: 0 }
    }
}

/// 流れ一つの記録。
#[derive(Clone, Copy, Debug, Save)]
struct Open {
    /// 参照の数。
    refs: u32,
    /// 中身の番号。
    id: u32,
    /// 位置。
    position: u32,
}

/// 流れ一つの今。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Now {
    /// 中身の番号。
    pub(super) id: u32,
    /// 位置。
    pub(super) position: u32,
    /// 中身。
    pub(super) data: Data,
}

impl Now {
    /// 位置と長さ。
    pub(super) const fn cursor(&self) -> Cursor {
        Cursor { position: self.position, length: self.data.length }
    }

    /// 今の位置の番地。
    pub(super) const fn place(&self) -> u32 {
        self.cursor().place(self.data.block)
    }
}

/// 参照を一つ減らした結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dropped {
    /// 流れは残る (残りの参照の数)。
    Kept(u32),
    /// 流れは消えた。中身は他の流れが持つ。
    Stream,
    /// 流れと中身が消えた。返すブロック。
    Content(u32),
}

/// 作った流れの全て。
#[derive(Debug, Default, Save)]
pub struct MemStreams {
    /// 流れの番地から、記録へ。
    open: BTreeMap<u32, Open>,
    /// 中身の番号から、中身へ。
    data: BTreeMap<u32, Data>,
    /// 次の中身の番号。
    next: u32,
}

/// 状態の食い違い。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

impl MemStreams {
    /// `this` が流れか。
    pub(super) fn holds(&self, this: u32) -> bool {
        self.open.contains_key(&this)
    }

    /// `this` の流れの今。この流れでないポインタは拒む。
    pub(super) fn now(&self, this: u32) -> Result<Now, Halt> {
        let open = self.open.get(&this).ok_or(Halt::Refused(ShlwapiCase::NotMemoryStream.into()))?;
        let data = self.content(open.id)?;
        Ok(Now { id: open.id, position: open.position, data })
    }

    /// 番号 `id` の中身。
    pub(super) fn content(&self, id: u32) -> Result<Data, Halt> {
        self.data.get(&id).copied().ok_or(broken("メモリの流れの中身"))
    }

    /// 番号 `id` の中身を置き換える。
    pub(super) fn put_content(&mut self, id: u32, data: Data) {
        self.data.insert(id, data);
    }

    /// 新しい中身を覚え、その番号を返す。
    pub(super) fn add_content(&mut self, data: Data) -> u32 {
        let id = self.next;
        self.next = id.wrapping_add(1);
        self.data.insert(id, data);
        id
    }

    /// 中身 `id` を持つ、位置 `position`・参照 1 の流れを番地 `this` に覚える。
    pub(super) fn open(&mut self, this: u32, id: u32, position: u32) -> Result<(), Halt> {
        let data = self.data.get_mut(&id).ok_or(broken("メモリの流れの中身"))?;
        data.sharers = added(data.sharers).ok_or(Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
        self.open.insert(this, Open { refs: 1, id, position });
        Ok(())
    }

    /// 流れ `this` の位置を置き換える。
    pub(super) fn seek_to(&mut self, this: u32, position: u32) -> Result<(), Halt> {
        self.open.get_mut(&this).ok_or(broken("メモリの流れの位置"))?.position = position;
        Ok(())
    }

    /// 流れ `this` の参照を一つ増やし、増やした後の数を返す。
    pub(super) fn add_ref(&mut self, this: u32) -> Result<u32, Halt> {
        let open = self.open.get_mut(&this).ok_or(Halt::Refused(ShlwapiCase::NotMemoryStream.into()))?;
        open.refs = added(open.refs).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        Ok(open.refs)
    }

    /// 流れ `this` の参照を一つ減らし、0 になれば流れを消す。
    pub(super) fn release(&mut self, this: u32) -> Result<Dropped, Halt> {
        let open = self.open.get_mut(&this).ok_or(Halt::Refused(ShlwapiCase::NotMemoryStream.into()))?;
        match released(open.refs).ok_or(broken("参照の数が 0 の流れ"))? {
            Released::Left(left) => {
                open.refs = left.get();
                Ok(Dropped::Kept(left.get()))
            }
            Released::Last => {
                let id = open.id;
                self.open.remove(&this);
                let shared = self.data.get_mut(&id).ok_or(broken("メモリの流れの中身"))?;
                match released(shared.sharers).ok_or(broken("分け合う流れの無い中身"))? {
                    Released::Left(left) => {
                        shared.sharers = left.get();
                        Ok(Dropped::Stream)
                    }
                    Released::Last => {
                        let block = shared.block;
                        self.data.remove(&id);
                        Ok(Dropped::Content(block))
                    }
                }
            }
        }
    }
}
