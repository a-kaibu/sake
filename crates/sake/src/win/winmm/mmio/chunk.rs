//! RIFF の塊 (MMCKINFO) の欄と、探し方と、終わりの位置。

/// mmioDescend の MMIO_FINDCHUNK・MMIO_FINDRIFF・MMIO_FINDLIST。
const MMIO_FINDCHUNK: u32 = 0x10;
const MMIO_FINDRIFF: u32 = 0x20;
const MMIO_FINDLIST: u32 = 0x40;
/// 塊の名前 'RIFF'・'LIST'。
pub(super) const RIFF: u32 = u32::from_le_bytes(*b"RIFF");
pub(super) const LIST: u32 = u32::from_le_bytes(*b"LIST");
/// 塊の頭 (名前と大きさ) の長さ。
const HEADER_LEN: u32 = 8;

/// MMCKINFO。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Chunk {
    /// ckid。
    pub id: u32,
    /// cksize。
    pub size: u32,
    /// fccType。
    pub form: u32,
    /// dwDataOffset。
    pub offset: u32,
    /// dwFlags。
    pub flags: u32,
}

impl Chunk {
    /// 5 語からの塊。
    ///
    /// # 契約
    /// - 後: MMCKINFO の欄の順の塊 @kani(winmm_chunk_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn([u32; 5]) -> Chunk)]
    pub(super) const fn from_words([id, size, form, offset, flags]: [u32; 5]) -> Chunk {
        Chunk { id, size, form, offset, flags }
    }

    /// 5 語の形。
    ///
    /// # 契約
    /// - 後: MMCKINFO の欄の順の語 @kani(winmm_chunk_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 5])]
    pub(super) const fn words(self) -> [u32; 5] {
        [self.id, self.size, self.form, self.offset, self.flags]
    }
}

/// mmioDescend の探し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Find {
    /// 次の塊。
    Next,
    /// 名前の塊 (MMIO_FINDCHUNK)。
    Named(u32),
    /// 種類の RIFF か LIST (MMIO_FINDRIFF・MMIO_FINDLIST)。
    Form {
        /// RIFF か LIST。
        id: u32,
        /// 種類。
        form: u32,
    },
}

impl Find {
    /// mmioDescend の旗 `flags` と、渡した塊 `wanted` の探し方。
    ///
    /// # 契約
    /// - 拒む: 0・MMIO_FINDCHUNK・MMIO_FINDRIFF・MMIO_FINDLIST の他の旗 (測っていない) なら `None`
    /// - 後: 0 は次の塊、MMIO_FINDCHUNK は名前 ckid、MMIO_FINDRIFF と MMIO_FINDLIST は種類 fccType の RIFF と LIST @kani(winmm_find_accepts) @test(sake::guests mmiomem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32, Chunk) -> Option<Find>)]
    pub(super) const fn of(flags: u32, wanted: Chunk) -> Option<Find> {
        match flags {
            0 => Some(Find::Next),
            MMIO_FINDCHUNK => Some(Find::Named(wanted.id)),
            MMIO_FINDRIFF => Some(Find::Form { id: RIFF, form: wanted.form }),
            MMIO_FINDLIST => Some(Find::Form { id: LIST, form: wanted.form }),
            _ => None,
        }
    }

    /// 名前 `id`・種類 `form` の塊が探すものか。
    ///
    /// # 契約
    /// - 後: 次の塊なら真、名前なら `id` が同じとき、RIFF・LIST なら `id` と `form` が共に同じとき真 @kani(winmm_find_accepts)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> bool)]
    pub(super) const fn accepts(self, id: u32, form: u32) -> bool {
        match self {
            Find::Next => true,
            Find::Named(wanted) => wanted == id,
            Find::Form { id: wanted, form: kind } => wanted == id && kind == form,
        }
    }
}

/// 塊の中身の始まり `offset` と大きさ `size` から、塊の後の位置。
///
/// # 契約
/// - 拒む: 偶数に切り上げた大きさ (0xFFFFFFFF は回って 0) を足した位置が 31 ビットを越えれば `None` (guest/mmiomem.golden の up.back・up.large・up.negative)
/// - 後: `offset` に偶数に切り上げた大きさを足した位置 (walk.odd.ascend・up.odd) @kani(winmm_chunk_end) @test(sake::guests mmiomem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (越えれば拒む)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
pub(super) const fn chunk_end(offset: u32, size: u32) -> Option<u32> {
    match offset.checked_add(size.wrapping_add(size & 1)) {
        Some(end) if end <= i32::MAX.cast_unsigned() => Some(end),
        Some(_) | None => None,
    }
}

/// 中身の始まりが `offset` の塊の頭が、親 `parent` の終わりより後ろにあるか。
///
/// # 契約
/// - 後: 頭 (`offset` の 8 バイト前) が親の中身の終わり以後なら真 (guest/mmiomem.golden の bound.6c は真、bound.6d は偽) @kani(winmm_beyond_parent) @test(sake::guests mmiomem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (広い整数で比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, Chunk) -> bool)]
pub(super) fn beyond_parent(offset: u32, parent: Chunk) -> bool {
    let start = u64::from(parent.offset).saturating_add(u64::from(HEADER_LEN));
    u64::from(offset) >= start.saturating_add(u64::from(parent.size))
}
