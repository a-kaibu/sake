//! ACMSTREAMHEADER の欄の場所。番地の幅の欄があるので幅で違う。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::word::Word;

use crate::record::Record;
use crate::state::Buffers;

#[cfg(test)]
mod tests;

/// 一つの幅の ACMSTREAMHEADER の欄の場所。`size` は構造体のバイト数で、`flags` と `kept` は dwReservedDriver の中の管理の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 構造体のバイト数。
    pub size: u32,
    /// pbSrc。
    pub source: u32,
    /// cbSrcLength。
    pub given: u32,
    /// cbSrcLengthUsed。
    pub used: u32,
    /// pbDst。
    pub target: u32,
    /// cbDstLength。
    pub room: u32,
    /// cbDstLengthUsed。
    pub wrote: u32,
    /// 管理が旗を置く語。
    pub flags: u32,
    /// 管理が流れ (番地の幅)、元 (番地の幅)、元の長さ、先 (番地の幅)、先の長さを詰めて覚える所。
    pub kept: u32,
}

/// 幅 `width` の欄の場所。
///
/// # 契約
/// - 後: msacm.h の 1 バイトに詰めた ACMSTREAMHEADER の配置。dwReservedDriver は 32 ビットで 10 語、x64 で 15 語 @test(prop_the_stream_header_fields_fit) @test(sake::guests x64acmstream::the_default_host_matches_windows)
#[must_use]
pub const fn layout(width: Word) -> Layout {
    match width {
        Word::Narrow => Layout { size: 84, source: 12, given: 16, used: 20, target: 28, room: 32, wrote: 36, flags: 44, kept: 64 },
        Word::Wide => Layout { size: 124, source: 16, given: 24, used: 28, target: 40, room: 48, wrote: 52, flags: 64, kept: 92 },
    }
}

/// 頭の `Layout::kept` に置くバイト。用意した流れと元と先で、`None` (下ろしたあと) は同じ長さの 0。
///
/// # 契約
/// - 後: 流れ、元、元の長さ、先、先の長さを詰めて並べる。番地と流れは番地の幅 @test(prop_the_kept_record_fills_the_reserved_words) @test(sake::guests x64acmuser::the_default_host_matches_windows)
#[must_use]
pub fn kept(width: Word, prepared: Option<(u32, Buffers)>) -> Vec<u8> {
    let (handle, now) = prepared.absent(Absent::Unset, (0, Buffers { source: 0, given: 0, target: 0, room: 0 }));
    Record::new(width).pointer(handle).pointer(now.source).dword(now.given).pointer(now.target).dword(now.room).bytes()
}

impl Layout {
    /// 頭の始めのバイトから、cbStruct と fdwStatus と元と先を読む。
    ///
    /// # 契約
    /// - 拒む: 足りないバイトと、4 GiB より上の番地は `None`
    /// - 後: 番地は幅の大きさで読む @test(prop_the_stream_header_reads_its_fields)
    #[must_use]
    pub fn read(self, width: Word, bytes: &[u8]) -> Option<(u32, u32, Buffers)> {
        let word = |at: u32| bytes.get(sake_num::host_len(at)..)?.first_chunk::<4>().map(|chunk| u32::from_le_bytes(*chunk));
        let address = |at: u32| match width {
            Word::Narrow => word(at),
            Word::Wide => {
                let chunk = bytes.get(sake_num::host_len(at)..)?.first_chunk::<8>()?;
                u32::try_from(u64::from_le_bytes(*chunk)).ok()
            }
        };
        let buffers = Buffers { source: address(self.source)?, given: word(self.given)?, target: address(self.target)?, room: word(self.room)? };
        Some((word(0)?, word(4)?, buffers))
    }
}
