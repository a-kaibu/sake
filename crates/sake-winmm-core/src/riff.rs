//! RIFF の塊 (MMCKINFO) の欄と、探し方と、終わりの位置。

#[cfg(kani)]
mod proofs;

use sake_save::Save;

/// mmioDescend の MMIO_FINDCHUNK・MMIO_FINDRIFF・MMIO_FINDLIST。
const MMIO_FINDCHUNK: u32 = 0x10;
const MMIO_FINDRIFF: u32 = 0x20;
const MMIO_FINDLIST: u32 = 0x40;
/// 塊の名前 'RIFF'・'LIST'。
pub const RIFF: u32 = u32::from_le_bytes(*b"RIFF");
/// 塊の名前 'LIST'。
pub const LIST: u32 = u32::from_le_bytes(*b"LIST");
/// 塊の頭 (名前と大きさ) の長さ。
pub const HEADER_LEN: u32 = 8;

/// MMCKINFO。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Chunk {
    /// ckid。
    #[save(1)]
    pub id: u32,
    /// cksize。
    #[save(2)]
    pub size: u32,
    /// fccType。
    #[save(3)]
    pub form: u32,
    /// dwDataOffset。
    #[save(4)]
    pub offset: u32,
    /// dwFlags。
    #[save(5)]
    pub flags: u32,
}

impl From<[u32; 5]> for Chunk {
    /// MMCKINFO の欄の順の 5 語からの塊。
    fn from([id, size, form, offset, flags]: [u32; 5]) -> Chunk {
        Chunk { id, size, form, offset, flags }
    }
}

/// mmioDescend の探し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Find {
    /// 次の塊。
    #[save(1)]
    Next,
    /// 名前の塊 (MMIO_FINDCHUNK)。
    #[save(2)]
    Named(#[save(1)] u32),
    /// 種類の RIFF か LIST (MMIO_FINDRIFF・MMIO_FINDLIST)。
    #[save(3)]
    Form {
        /// RIFF か LIST。
        #[save(1)]
        id: u32,
        /// 種類。
        #[save(2)]
        form: u32,
    },
}

impl Find {
    /// mmioDescend の旗 `flags` と、渡した塊 `wanted` の探し方。
    ///
    /// # 契約
    /// - 拒む: 0・MMIO_FINDCHUNK・MMIO_FINDRIFF・MMIO_FINDLIST の他の旗 (測っていない) なら `None`
    /// - 後: 0 は次の塊、MMIO_FINDCHUNK は名前 ckid、MMIO_FINDRIFF と MMIO_FINDLIST は種類 fccType の RIFF と LIST @kani(winmm_find_accepts) @test(sake::guests mmiomem::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(flags: u32, wanted: Chunk) -> Option<Find> {
        match flags {
            0 => Some(Find::Next),
            MMIO_FINDCHUNK => Some(Find::Named(wanted.id)),
            MMIO_FINDRIFF => Some(Find::Form { id: RIFF, form: wanted.form }),
            MMIO_FINDLIST => Some(Find::Form { id: LIST, form: wanted.form }),
            _ => None,
        }
    }

    /// 塊 `chunk` の名前と種類が探すものか。
    ///
    /// # 契約
    /// - 後: 次の塊なら真、名前なら ckid が同じとき、RIFF・LIST なら ckid と fccType が共に同じとき真 @kani(winmm_find_accepts)
    #[must_use]
    pub const fn accepts(self, chunk: &Chunk) -> bool {
        match self {
            Find::Next => true,
            Find::Named(wanted) => wanted == chunk.id,
            Find::Form { id, form } => id == chunk.id && form == chunk.form,
        }
    }
}

impl Chunk {
    /// 塊の後の位置: 中身の始まりに、偶数に切り上げた大きさを足した位置。
    ///
    /// # 契約
    /// - 拒む: 偶数に切り上げた大きさ (0xFFFFFFFF は回って 0) を足した位置が 31 ビットを越えれば `None` (guest/mmiomem.golden の up.back・up.large・up.negative)
    /// - 後: `offset` に偶数に切り上げた大きさを足した位置 (walk.odd.ascend・up.odd) @kani(winmm_chunk_end) @test(sake::guests mmiomem::the_default_host_matches_windows)
    #[must_use]
    pub const fn end(&self) -> Option<u32> {
        match self.offset.checked_add(self.size.wrapping_add(self.size & 1)) {
            Some(end) if end <= i32::MAX.cast_unsigned() => Some(end),
            Some(_) | None => None,
        }
    }

    /// 中身の始まりが `offset` の塊の頭が、この塊の終わりより後ろにあるか。
    ///
    /// # 契約
    /// - 後: 頭 (`offset` の 8 バイト前) がこの塊の中身の終わり以後なら真 (guest/mmiomem.golden の bound.6c は真、bound.6d は偽) @kani(winmm_beyond_parent) @test(sake::guests mmiomem::the_default_host_matches_windows)
    #[must_use]
    pub fn excludes(&self, offset: u32) -> bool {
        let start = u64::from(self.offset).saturating_add(u64::from(HEADER_LEN));
        u64::from(offset) >= start.saturating_add(u64::from(self.size))
    }

    /// 今の位置 `position` までの、この塊の中身の大きさ。
    ///
    /// # 契約
    /// - 拒む: 位置が中身より前なら `None` (guest/mmiowrite.golden の tight.before.ascend)
    /// - 後: 中身の始まりからの数 @kani(winmm_chunk_written) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    #[must_use]
    pub const fn written(&self, position: u32) -> Option<u32> {
        if position.cast_signed() < self.offset.cast_signed() { None } else { Some(position.wrapping_sub(self.offset)) }
    }
}
