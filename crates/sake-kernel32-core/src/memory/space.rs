//! プロセスの仮想メモリの覚え (確保とページの印) と、その確保・解放・確定・解除。
//!
//! マッピングそのものの記録は kome にあり、ここからは [`Mapper`] の口だけで触る。試験は偽の [`Mapper`] を使い、
//! 資源が尽きる場面を差し込む。

use core::ops::Range;
use kome::{BackingId, ProcessId, Prot, Resource};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_core::end::Broken;
use sake_winapi::step::Halt;

use super::marks::Marks;
use super::regions::{self, Region};
use super::views::Source;
use crate::cases::Kernel32Case;
use crate::sync::{SectionKey, ViewKind};

pub mod calls;
pub mod entry;
pub mod fixed;
pub mod pages;
pub mod query;
pub mod take;

#[cfg(test)]
pub(crate) mod tests;
#[cfg(kani)]
mod proofs;

/// 覚えとマッピングが食い違った (内部の障害)。
pub(crate) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// kome のマッピング一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapped {
    /// 先頭の番地。
    pub first: u32,
    /// 最後の番地 (含む)。
    pub last: u32,
    /// 権限。
    pub prot: Prot,
    /// 実体がある (予約だけでない)。
    pub backed: bool,
}

/// 探す空き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// バイト数。
    pub len: u32,
    /// 始まりの境。
    pub align: u32,
    /// 探す所。
    pub within: Region,
}

/// 一つのプロセスのマッピングを置く・外す・調べる口。
pub trait Mapper {
    /// `gap` に合う空き。
    ///
    /// # Errors
    /// kome の失敗。
    fn find_free(&mut self, gap: Gap) -> Result<Option<u32>, Halt>;

    /// 番地 `at` を含むか、それより後の最初のマッピング。
    ///
    /// # Errors
    /// kome の失敗か、32 ビットに収まらないマッピング。
    fn next(&mut self, at: u32) -> Result<Option<Mapped>, Halt>;

    /// 予約だけのマッピングを置く。
    ///
    /// # Errors
    /// kome の失敗。資源が尽きれば `Ok(Err(資源))`。
    fn reserve(&mut self, region: Region) -> Result<Result<(), Resource>, Halt>;

    /// 0 で埋まった実体を置く。
    ///
    /// # Errors
    /// kome の失敗。資源が尽きれば `Ok(Err(資源))`。
    fn commit(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt>;

    /// マッピングを外す (確定を差し替える途中の一手)。
    ///
    /// # Errors
    /// kome の失敗。
    fn unmap(&mut self, region: Region) -> Result<(), Halt>;

    /// マッピングを外してプロセスへ返す (メモリの量の覚えにも数える)。終わったプロセスでは何もしない。
    ///
    /// # Errors
    /// kome の失敗。
    fn give_back(&mut self, region: Region) -> Result<(), Halt>;

    /// 権限を変える。
    ///
    /// # Errors
    /// kome の失敗。資源が尽きれば `Ok(Err(資源))`。
    fn protect(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt>;

    /// プロセス `process` の `region` に、実体 `source` を見せる。
    ///
    /// # Errors
    /// kome の失敗。資源が尽きれば `Ok(Err(資源))`。
    fn show(&mut self, process: ProcessId, region: Region, source: Source, prot: Prot) -> Result<Result<(), Resource>, Halt>;

    /// プロセス `process` の `region` のマッピングを外す (実体を差し替える途中の一手)。
    ///
    /// # Errors
    /// kome の失敗。
    fn uncover(&mut self, process: ProcessId, region: Region) -> Result<(), Halt>;

    /// ページ `page` の見せている実体。予約だけなら `None`。
    ///
    /// # Errors
    /// 何も置かれていないページ。
    fn shown(&mut self, page: u32) -> Result<Option<BackingId>, Halt>;

    /// `pages` の始まりから終わりの手前で、まだ書いていない写しのページかどうかと、その並びの終わり。
    fn unwritten(&mut self, pages: Range<u32>) -> (bool, u32);
}

/// 写像の見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct View {
    /// 写像。
    pub section: SectionKey,
    /// 写像の中の先頭の位置。
    pub offset: u32,
    /// 見え方の権限。
    pub kind: ViewKind,
}

/// 確保を取った所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Origin {
    /// `VirtualAlloc`。
    Virtual,
    /// 実行ファイルと DLL のイメージ。
    Image,
    /// スレッドのスタック。
    Stack,
    /// プロセスのヒープ。
    Heap,
    /// `HeapCreate` のヒープ。
    CreatedHeap,
    /// 環境の文字列。
    Environment,
    /// スレッドごとの TLS。
    ThreadTls,
    /// COM の表。
    Com,
    /// DIB の画素。
    DibBits,
    /// サーフェスの画素。
    Surface,
    /// Uniscribe の表。
    ScriptTables,
    /// OpenGL の文字列。
    GlTexts,
    /// `DirectSound` のバッファ。
    SoundBuffer,
    /// 写像の見え方。
    View(View),
    /// 像の写像 (SEC_IMAGE) の見え方。
    ImageView(SectionKey),
}

/// `VirtualQuery` の型の答え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Same(u32),
    Unmeasured(Kernel32Case),
}

/// `MEM_PRIVATE`。
pub const MEM_PRIVATE: u32 = 0x2_0000;
/// `MEM_IMAGE`。
pub const MEM_IMAGE: u32 = 0x100_0000;
/// `MEM_MAPPED`。
pub const MEM_MAPPED: u32 = 0x4_0000;

impl Origin {
    const fn query_type(self) -> Shape {
        match self {
            Self::Virtual
            | Self::SoundBuffer
            | Self::Stack
            | Self::Heap
            | Self::CreatedHeap
            | Self::Environment
            | Self::ThreadTls
            | Self::Com
            | Self::DibBits => Shape::Same(MEM_PRIVATE),
            Self::Image | Self::ImageView(_) => Shape::Same(MEM_IMAGE),
            Self::View(_) => Shape::Same(MEM_MAPPED),
            Self::Surface => Shape::Unmeasured(Kernel32Case::AddressInSurfacePixels),
            Self::GlTexts => Shape::Unmeasured(Kernel32Case::AddressInGlTexts),
            Self::ScriptTables => Shape::Unmeasured(Kernel32Case::AddressInScriptTables),
        }
    }
}

/// 確保一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Allocation {
    /// バイト数。
    pub len: u32,
    /// 確保の時の `PAGE_*`。
    pub protect: u32,
    /// 取った所。
    pub origin: Origin,
}

impl Allocation {
    /// 写像の見え方なら、その見え方。
    #[must_use]
    pub const fn mapped_view(self) -> Option<View> {
        match self.origin {
            Origin::View(view) => Some(view),
            Origin::Virtual
            | Origin::Image
            | Origin::ImageView(_)
            | Origin::Stack
            | Origin::Heap
            | Origin::CreatedHeap
            | Origin::Environment
            | Origin::ThreadTls
            | Origin::Com
            | Origin::DibBits
            | Origin::Surface
            | Origin::ScriptTables
            | Origin::GlTexts
            | Origin::SoundBuffer => None,
        }
    }

    /// 像の写像の見え方も含め、見せている写像。
    #[must_use]
    pub const fn section(self) -> Option<SectionKey> {
        match (self.origin, self.mapped_view()) {
            (Origin::ImageView(key), _) => Some(key),
            (_, Some(view)) => Some(view.section),
            _ => None,
        }
    }
}

/// プロセスの仮想メモリの覚え。
#[derive(Debug, Default, Save)]
pub struct Space {
    /// 先頭の番地ごとの確保。
    pub allocations: BTreeMap<u32, Allocation>,
    /// ページの実行と固定の印。
    pub marks: Marks,
}

impl Space {
    /// 番地 `addr` を含む確保と、その先頭。
    #[must_use]
    pub fn at(&self, addr: u32) -> Option<(u32, Allocation)> {
        let (&base, &allocation) = self.allocations.range(..=addr).next_back()?;
        Region { base, len: allocation.len }.contains(addr).then_some((base, allocation))
    }

    /// 全ての確保のバイト数。
    #[must_use]
    pub fn bytes(&self) -> u32 {
        regions::total(self.allocations.values().map(|allocation| allocation.len))
    }
}

/// 覚えと口を借りた、仮想メモリの一手。
pub struct Vm<'a> {
    /// 覚え。
    pub space: &'a mut Space,
    /// kome の口。
    pub mapper: &'a mut dyn Mapper,
}
