//! 作った流れと、流れが分け合う中身の表。

use sake_ordered::BTreeMap;

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::step::Halt;

use crate::cases::Ole32Case;
use crate::flow::Spot;

/// 流れが分け合う中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shared {
    /// 中身のブロックの手。固定のブロックは伸びると変わる。
    pub memory: u32,
    /// 最後の流れが消えるときに、ブロックを解放するか (fDeleteOnRelease)。
    pub delete: bool,
    /// 流れの大きさ。
    pub size: u32,
}

/// 一つの流れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct View {
    /// 分け合う中身の番号。
    pub shared: u32,
    /// 位置。
    pub at: Spot<u32>,
}

impl View {
    /// 流れの位置。
    ///
    /// # 契約
    /// - 拒む: 読み手だけが知る位置は `AdriftStream` で止まる
    /// - 後: 先頭からのバイト数 @test(only_a_counted_place_is_answered) @test(sake::guests olestream::the_default_host_matches_windows)
    pub fn at(self) -> Result<u32, Halt> {
        self.at.known().ok_or(Halt::Refused(Ole32Case::AdriftStream.into()))
    }
}

/// 流れを手放した後に残ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    /// 流れは残る (残りの参照の数)。
    Kept(u32),
    /// 流れは消えた。中身は他の流れが持つ。
    Stream,
    /// 流れと中身が消えた。
    Content(Shared),
}

/// 中身を分け合う流れの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Twins {
    /// 写す元の流れ。
    pub from: u32,
    /// 作る流れの区画。
    pub twin: u32,
}

/// 参照の数と値。
#[derive(Clone, Copy, Debug, Save)]
struct Counted<T> {
    /// 参照の数。
    refs: u32,
    /// 値。
    value: T,
}

/// 作った流れと、その中身。
#[derive(Debug, Default, Save)]
pub struct Streams {
    /// 流れ (COM の区画の番地から)。
    views: BTreeMap<u32, Counted<View>>,
    /// 中身 (番号から)。参照の数は、分け合う流れの数。
    shared: BTreeMap<u32, Counted<Shared>>,
    /// 次の中身の番号。
    next: u32,
}

/// 表に無い流れ。
fn not_stream() -> Halt {
    Halt::Refused(Ole32Case::NotStream.into())
}

/// 中身の番号の無い流れ。
const fn lost() -> Halt {
    Halt::Broken(Broken::State("流れの中身が無い"))
}

/// 数があふれた。
const fn full() -> Halt {
    Halt::Exhausted(kome::Resource::Objects)
}

impl crate::registry::Streams for Streams {
    fn owns(&self, stream: sake_winapi::guest::Va) -> bool {
        self.contains(stream.get())
    }
}

impl Streams {
    /// 流れか。
    ///
    /// # 契約
    /// - 後: CreateStreamOnHGlobal か Clone の作った、消えていない流れなら真 @test(a_stream_is_shared_until_every_holder_leaves)
    #[must_use]
    pub fn contains(&self, stream: u32) -> bool {
        self.views.contains_key(&stream)
    }

    /// 流れ `stream` の位置と中身。
    ///
    /// # Errors
    ///
    /// 流れでなければ拒む。
    ///
    /// # 契約
    /// - 後: 流れの位置と中身 @test(a_stream_is_shared_until_every_holder_leaves)
    pub fn found(&self, stream: u32) -> Result<(View, Shared), Halt> {
        let view = self.views.get(&stream).ok_or_else(not_stream)?.value;
        let shared = self.shared.get(&view.shared).ok_or_else(lost)?.value;
        Ok((view, shared))
    }

    /// 中身 `content` の流れを、区画 `stream` に位置 0 で作る。
    ///
    /// # Errors
    ///
    /// 中身の番号が尽きれば上限。
    ///
    /// # 契約
    /// - 後: 参照 1・位置 0 の流れ @test(a_stream_is_shared_until_every_holder_leaves)
    pub fn open(&mut self, stream: u32, content: Shared) -> Result<(), Halt> {
        let number = self.next;
        self.next = number.checked_add(1).ok_or_else(full)?;
        self.shared.insert(number, Counted { refs: 1, value: content });
        self.views.insert(stream, Counted { refs: 1, value: View { shared: number, at: Spot::At(0) } });
        Ok(())
    }

    /// 流れ `from` と中身を分け合い、同じ位置から始まる流れを、区画 `twin` に作る。
    ///
    /// # Errors
    ///
    /// 流れでなければ拒む。分け合う数があふれれば上限。
    ///
    /// # 契約
    /// - 後: 参照 1 で、同じ中身・同じ位置の流れ @test(a_stream_is_shared_until_every_holder_leaves)
    pub fn split(&mut self, Twins { from, twin }: Twins) -> Result<(), Halt> {
        let (view, _) = self.found(from)?;
        let shared = self.shared.get_mut(&view.shared).ok_or_else(lost)?;
        shared.refs = shared.refs.checked_add(1).ok_or_else(full)?;
        self.views.insert(twin, Counted { refs: 1, value: view });
        Ok(())
    }

    /// 流れ `stream` の参照を一つ増やす。
    ///
    /// # Errors
    ///
    /// 流れでなければ拒む。数があふれれば上限。
    ///
    /// # 契約
    /// - 後: 増やした後の数 @test(a_stream_is_shared_until_every_holder_leaves)
    pub fn retain(&mut self, stream: u32) -> Result<u32, Halt> {
        let view = self.views.get_mut(&stream).ok_or_else(not_stream)?;
        view.refs = view.refs.checked_add(1).ok_or_else(full)?;
        Ok(view.refs)
    }

    /// 流れ `stream` の参照を一つ減らし、0 になれば消す。
    ///
    /// # Errors
    ///
    /// 流れでなければ拒む。
    ///
    /// # 契約
    /// - 後: 残るものを [`Dropped`] で返す @test(a_stream_is_shared_until_every_holder_leaves)
    pub fn release(&mut self, stream: u32) -> Result<Dropped, Halt> {
        let view = self.views.get_mut(&stream).ok_or_else(not_stream)?;
        view.refs = view.refs.checked_sub(1).ok_or_else(lost)?;
        if view.refs != 0 {
            return Ok(Dropped::Kept(view.refs));
        }
        let number = view.value.shared;
        self.views.remove(&stream);
        let shared = self.shared.get_mut(&number).ok_or_else(lost)?;
        shared.refs = shared.refs.checked_sub(1).ok_or_else(lost)?;
        if shared.refs != 0 {
            return Ok(Dropped::Stream);
        }
        let content = shared.value;
        self.shared.remove(&number);
        Ok(Dropped::Content(content))
    }

    /// 流れ `stream` の位置を `at` にする。
    ///
    /// # Errors
    ///
    /// 流れでなければ拒む。
    ///
    /// # 契約
    /// - 後: 位置が `at` @test(a_stream_is_shared_until_every_holder_leaves)
    pub fn move_to(&mut self, stream: u32, at: Spot<u32>) -> Result<(), Halt> {
        self.views.get_mut(&stream).ok_or_else(not_stream)?.value.at = at;
        Ok(())
    }

    /// 番号 `number` の中身を `content` に置き換える。
    ///
    /// # Errors
    ///
    /// 中身が無ければ内部の障害。
    ///
    /// # 契約
    /// - 後: `number` の中身は `content` で、分け合う流れの全てから見える @test(a_stream_is_shared_until_every_holder_leaves)
    pub fn replace(&mut self, number: u32, content: Shared) -> Result<(), Halt> {
        self.shared.get_mut(&number).ok_or_else(lost)?.value = content;
        Ok(())
    }
}
