//! `GlobalAlloc`・`LocalAlloc` の旗と、動かせるブロックの覚え。
//!
//! Global と Local の違いは、捨てられる印の値 (GMEM_DISCARDABLE 0x100、LMEM_DISCARDABLE 0xF00) と DDE の
//! 共有の印 (Global だけ)。項目の旗の語は Windows 実機と同じ並び (guest/globalmem.golden の *.entry)。

use sake_save::Save;

#[cfg(test)]
mod tests;

/// GMEM_MOVEABLE・LMEM_MOVEABLE
pub const MOVEABLE: u32 = 0x0002;
/// GMEM_ZEROINIT・LMEM_ZEROINIT
pub const ZEROINIT: u32 = 0x0040;
/// GMEM_MODIFY・LMEM_MODIFY
const MODIFY: u32 = 0x0080;
/// GMEM_DDESHARE
pub const DDESHARE: u32 = 0x2000;
/// GlobalFlags・LocalFlags の捨てた印 (GMEM_DISCARDED・LMEM_DISCARDED)。
const DISCARDED: u32 = 0x4000;

/// どちらの組の関数か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// `Global*`
    Global,
    /// `Local*`
    Local,
}

/// `GlobalAlloc`・`LocalAlloc` が取るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alloc {
    /// ヒープのブロックそのもの。
    Fixed {
        /// ヒープに頼むバイト数。
        size: u32,
        /// 0 で埋める。
        zeroed: bool,
    },
    /// 項目と中身。
    Moveable {
        /// 0 で埋める。
        zeroed: bool,
        /// 捨てられる印。
        discardable: bool,
        /// DDE の共有の印。
        shared: bool,
    },
}

/// 確保を断る旗 (Windows で測っていない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocRefused {
    /// 組の扱わない旗。
    OtherFlags,
    /// 固定のブロックの捨てられる印か DDE の共有の印。
    FixedDiscardableOrShared,
}

impl Family {
    /// 捨てられる印の値。
    ///
    /// # 契約
    /// - 後: 組の捨てられる印の値 @test(flags_report_what_the_block_is) @test(sake::guests globalmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[must_use]
    pub const fn discardable(self) -> u32 {
        match self {
            Family::Global => 0x0100,
            Family::Local => 0x0F00,
        }
    }

    /// 組の扱う旗の全て。
    const fn known(self) -> u32 {
        let shared = match self {
            Family::Global => DDESHARE,
            Family::Local => 0,
        };
        MOVEABLE | ZEROINIT | MODIFY | self.discardable() | shared
    }

    /// 組の関数の名前。
    #[must_use]
    pub const fn name(self, global: &'static str, local: &'static str) -> &'static str {
        match self {
            Family::Global => global,
            Family::Local => local,
        }
    }

    /// `asked` を確保するときに取るもの。
    ///
    /// # 契約
    /// - 後: MOVEABLE が無ければ固定のブロック (Global は 0 バイトなら 1、Local はそのまま)、あれば印の付いた動かせるブロック @test(allocation_reads_each_flag) @test(sake::guests globalmem::the_default_host_matches_windows)
    /// - 拒む: MODIFY か組の扱わない旗は `OtherFlags`、固定のブロックの捨てられる印か DDE の共有の印は `FixedDiscardableOrShared`
    ///
    /// 篩型で絞らない: 旗と大きさはゲストの値で、u32 の全ての値をとる
    pub fn alloc(self, Asked { flags, bytes }: Asked) -> Result<Alloc, AllocRefused> {
        if flags & !(self.known() & !MODIFY) != 0 {
            return Err(AllocRefused::OtherFlags);
        }
        let zeroed = flags & ZEROINIT != 0;
        if flags & MOVEABLE != 0 {
            return Ok(Alloc::Moveable { zeroed, discardable: flags & self.discardable() != 0, shared: flags & DDESHARE != 0 });
        }
        if flags & (self.discardable() | DDESHARE) != 0 {
            return Err(AllocRefused::FixedDiscardableOrShared);
        }
        let size = match self {
            Family::Global => bytes.max(1),
            Family::Local => bytes,
        };
        Ok(Alloc::Fixed { size, zeroed })
    }

    /// `GlobalReAlloc`・`LocalReAlloc` の旗 `flags` を組が扱うか。
    ///
    /// # 契約
    /// - 後: 組の扱う旗の外のビットが無ければ真 @test(reallocation_follows_the_block_and_the_flags)
    ///
    /// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
    #[must_use]
    pub const fn accepts_resize(self, flags: u32) -> bool {
        flags & !self.known() == 0
    }

    /// 手の指すもの `block` を `asked` に伸縮するときにすること。
    ///
    /// # 契約
    /// - 前: 旗は [`Family::accepts_resize`] が真 @caller
    /// - 後: MODIFY は固定のブロックなら何もせず、動かせるブロックなら捨てられる印を変える。固定のブロックは伸縮する。動かせるブロックは、0 バイトなら鍵があれば何もせずに失敗し、無ければ中身を捨て、他は中身を伸縮する (鍵があれば MOVEABLE のときだけ動かしてよい) @test(reallocation_follows_the_block_and_the_flags) @test(sake::guests globalmem::the_default_host_matches_windows)
    /// - 拒む: 固定のブロックを MODIFY で動かせるブロックにする、固定のブロックを 0 バイトにする、MOVEABLE の無い 0 バイトへの伸縮
    ///
    /// 篩型で絞らない: 旗と大きさはゲストの値で、u32 の全ての値をとる
    pub const fn resize(self, block: Block, Asked { flags, bytes }: Asked) -> Result<Resize, ResizeRefused> {
        let zeroed = flags & ZEROINIT != 0;
        let may_move = flags & MOVEABLE != 0;
        let modify = flags & MODIFY != 0;
        match block {
            Block::Fixed if modify && may_move => Err(ResizeRefused::ModifyFixedToMoveable),
            Block::Fixed if modify => Ok(Resize::Keep),
            Block::Fixed if bytes == 0 => Err(ResizeRefused::FixedToZero),
            Block::Fixed => Ok(Resize::Fixed { zeroed, may_move }),
            Block::Moveable(block) if modify => Ok(Resize::Mark(Moveable { discardable: flags & self.discardable() != 0, ..block })),
            Block::Moveable(_) if bytes == 0 && !may_move => Err(ResizeRefused::ZeroWithoutMoveable),
            Block::Moveable(block) if bytes == 0 && block.locks != 0 => Ok(Resize::Locked),
            Block::Moveable(block) if bytes == 0 => Ok(Resize::Discard(block)),
            Block::Moveable(block) => Ok(Resize::Data { block, zeroed, may_move: may_move || block.locks == 0 }),
        }
    }
}

/// 確保と伸縮で頼まれたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 旗 (GMEM_*・LMEM_*)。
    pub flags: u32,
    /// 大きさ (バイト)。
    pub bytes: u32,
}

/// 手が指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// 動かせるブロック。
    Moveable(Moveable),
    /// 固定のブロック (ヒープのブロック)。
    Fixed,
}

/// 伸縮ですること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resize {
    /// 何も変えずに手を返す。
    Keep,
    /// 固定のブロックを伸縮する。
    Fixed {
        /// 伸びた所を 0 で埋める。
        zeroed: bool,
        /// 動かしてよい。
        may_move: bool,
    },
    /// 覚えをこれにする (捨てられる印の変更)。
    Mark(Moveable),
    /// 鍵のあるブロックは捨てない。
    Locked,
    /// このブロックの中身を捨てる。
    Discard(Moveable),
    /// 動かせるブロックの中身を伸縮する (捨てたブロックには新しい中身を置く)。
    Data {
        /// 変える前の覚え。
        block: Moveable,
        /// 伸びた所を 0 で埋める。
        zeroed: bool,
        /// 中身を動かしてよい。
        may_move: bool,
    },
}

/// 伸縮を断る組み合わせ (Windows で測っていない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeRefused {
    /// 固定のブロックを MODIFY で動かせるブロックにする。
    ModifyFixedToMoveable,
    /// 固定のブロックを 0 バイトにする。
    FixedToZero,
    /// MOVEABLE の無い 0 バイトへの伸縮。
    ZeroWithoutMoveable,
}

/// 動かせるブロックの覚え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Moveable {
    /// 中身のヒープのブロック。捨てたなら `None`。
    #[save(1)]
    pub data: Option<u32>,
    /// 頼まれた大きさ (捨てたなら 0)。
    #[save(2)]
    pub size: u32,
    /// 鍵の数 (上限 255)。
    #[save(3)]
    pub locks: u8,
    /// 捨てられる印。
    #[save(4)]
    pub discardable: bool,
    /// DDE の共有の印。
    #[save(5)]
    pub shared: bool,
}

impl Moveable {
    /// 項目の旗の語 (Windows 実機と同じ並び)。
    ///
    /// # 契約
    /// - 後: 使用中 1、動かせる 2、捨てられる 4、捨てた 8、DDE の共有 0x8000、ビット 16 から鍵の数 @test(flags_report_what_the_block_is) @test(sake::guests globalmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[must_use]
    pub fn entry(self) -> u32 {
        let mut flags = 0x1 | 0x2 | u32::from(self.locks) << 16;
        if self.discardable {
            flags |= 0x4;
        }
        if self.data.is_none() {
            flags |= 0x8;
        }
        if self.shared {
            flags |= 0x8000;
        }
        flags
    }

    /// `GlobalFlags`・`LocalFlags` の答え。
    ///
    /// # 契約
    /// - 後: 鍵の数、捨てられる印 (組の値)、捨てた 0x4000、Global なら DDE の共有 0x2000 @test(flags_report_what_the_block_is) @test(sake::guests globalmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[must_use]
    pub fn flags(self, family: Family) -> u32 {
        let mut flags = u32::from(self.locks);
        if self.discardable {
            flags |= family.discardable();
        }
        if self.data.is_none() {
            flags |= DISCARDED;
        }
        if self.shared && family == Family::Global {
            flags |= DDESHARE;
        }
        flags
    }

    /// 鍵を一つ足した覚えと中身の指し先。
    ///
    /// # 契約
    /// - 後: 鍵の数を一つ足す (255 で止まる) @test(locks_count_up_to_the_limit_and_back) @test(sake::guests globalmem::the_default_host_matches_windows)
    /// - 拒む: 捨てたブロックは `None`
    ///
    /// 篩型で絞らない: 鍵の数は u8 の全ての値をとる
    #[must_use]
    pub fn locked(self) -> Option<(Moveable, u32)> {
        let data = self.data?;
        Some((Moveable { locks: self.locks.saturating_add(1), ..self }, data))
    }

    /// 鍵を一つ外した覚え。
    ///
    /// # 契約
    /// - 後: 鍵の数を一つ引く @test(locks_count_up_to_the_limit_and_back) @test(sake::guests globalmem::the_default_host_matches_windows)
    /// - 拒む: 鍵が無ければ `None`
    ///
    /// 篩型で絞らない: 鍵の数は u8 の全ての値をとる
    #[must_use]
    pub fn unlocked(self) -> Option<Moveable> {
        let locks = self.locks.checked_sub(1)?;
        Some(Moveable { locks, ..self })
    }
}
