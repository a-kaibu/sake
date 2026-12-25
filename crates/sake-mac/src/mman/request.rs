//! `mmap` の引数の読み方: 断る形と、置き方。ファイルの層もメモリも呼ばない計算。

use sake_cpu::alu::low32;
use sake_process::space::{PAGE_BYTES, page_down};

use super::Request;

pub(super) const MAP_FIXED: u32 = 0x10;
pub(super) const MAP_ANONYMOUS: u32 = 0x1000;
/// 4 GiB より下に置く。
const MAP_LOW: u32 = 0x8000;
/// 断らない旗の全て。ファイルの無い対応づけでは、`MAP_OF_FILES` も断る。
const MAP_TAKEN: u32 = 0xE_F7F3;
const MAP_OF_FILES: u32 = 0x6000;
/// ファイルの無い対応づけの記述子は、-1 か、この中のビット (VM_MAKE_TAG の印と、[`TAG_LARGE`] を含む三つの旗)。
const TAGS: u32 = 0xFF01_0006;
/// 大きなページで置く。この範囲では置けない。
const TAG_LARGE: u32 = 0x1_0000;
const NO_FILE: u32 = u32::MAX;

/// 番地を選ばない対応づけを探し始める、最も低い番地。x86-64 の実行ファイルの page zero は、普通はここまで。
pub(super) const SEARCH_LOWEST: u64 = 1 << 32;

/// 引数の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// `offset` の、ページの中の位置。
    pub within: u64,
    /// ファイルの中の、置き始めるページの位置。
    pub from: u64,
    /// 置くバイト数 (ページの倍数)。
    pub bytes: u64,
    pub anonymous: bool,
    pub fixed: bool,
    /// 決まった番地に置くときの始まり (`at` から `within` を引いたもの)。
    pub start: u64,
}

/// 置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placement {
    /// 長さが 0 なので、何も置かない。
    Nothing,
    /// この番地へ。
    Fixed(u64),
    /// この番地から上の空きへ。
    Above(u64),
}

/// 置けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unplaceable {
    /// ENOMEM。
    NoMemory,
    /// 4 GiB より下は確かめていない使い方。
    LowAddress,
    /// page zero は確かめていない使い方。
    PageZero,
}

/// 長さ・旗・決まった番地・印を読む。正しくなければ `None` (EINVAL)。
///
/// # 契約
/// - 拒む: 長さと位置の和が回る、知らない旗、ファイルの無い対応づけのファイルの旗と印、決まった番地がページの境でないか終わりが回れば `None` @test(sake-mac mman::request::tests::a_shape_is_what_the_wide_count_says)
/// - 後: ページに直した形
///
/// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
pub(super) fn shape(request: &Request) -> Option<Shape> {
    let Request { at, size, flags, fd, offset, .. } = *request;
    let within = offset % PAGE_BYTES;
    let from = offset.saturating_sub(within);
    // (ファイルの中の終わりも、符号の無い数として回らないこと)
    let bytes = size.checked_add(within).and_then(|size| size.checked_next_multiple_of(PAGE_BYTES)).filter(|bytes| size == 0 || from.checked_add(*bytes).is_some())?;
    let (anonymous, fixed) = (flags & MAP_ANONYMOUS != 0, flags & MAP_FIXED != 0);
    if flags & !MAP_TAKEN != 0 || anonymous && flags & MAP_OF_FILES != 0 {
        return None;
    }
    let start = at.wrapping_sub(within);
    if fixed && (page_down(start) != start || start.checked_add(bytes).is_none()) {
        return None;
    }
    let tag = low32(u64::from(fd.cast_unsigned()));
    if anonymous && tag != NO_FILE && tag & !TAGS != 0 {
        return None;
    }
    Some(Shape { within, from, bytes, anonymous, fixed, start })
}

/// どこへ置くか。`lowest` は page zero の終わり。
///
/// # 契約
/// - 拒む: macOS と同じ順に、大きなページの印、4 GiB より下、page zero、`MAP_LOW` @test(sake-mac mman::request::tests::placement_is_decided_in_order)
/// - 後: 長さが 0 なら何も置かない。決まった番地か、探し始める番地
///
/// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
pub(super) fn placement(request: &Request, shape: &Shape, lowest: u64) -> Result<Placement, Unplaceable> {
    let Request { at, size, flags, fd, .. } = *request;
    if size == 0 {
        return Ok(Placement::Nothing);
    }
    let tag = low32(u64::from(fd.cast_unsigned()));
    if shape.anonymous && tag != NO_FILE && tag & TAG_LARGE != 0 {
        return Err(Unplaceable::NoMemory);
    }
    let wish = if shape.fixed { shape.start } else { at };
    if wish < SEARCH_LOWEST && (shape.fixed || wish != 0 || flags & MAP_LOW != 0) {
        return Err(Unplaceable::LowAddress);
    }
    if shape.fixed && shape.start < lowest {
        return Err(Unplaceable::PageZero);
    }
    if flags & MAP_LOW != 0 {
        return Err(Unplaceable::NoMemory);
    }
    Ok(if shape.fixed { Placement::Fixed(shape.start) } else { Placement::Above(at) })
}

#[cfg(test)]
mod tests;
