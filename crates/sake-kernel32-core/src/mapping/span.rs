//! 見え方の範囲と、ファイルを裏にする写像の大きさの規則。

use sake_geom::Span as Range;
use sake_winapi::error::WinError;

use crate::cases::Kernel32Case;
use crate::memory::pages::PAGE;
use crate::memory::regions::{At as Offset, Region};
use super::rules::{MAPPED_ALIGNMENT, VIEW_ALIGN};

/// ERROR_FILE_INVALID
const FILE_INVALID: WinError = WinError::code::<1006>();

/// 見え方の範囲の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// 写像の中の位置と、見え方の長さ (ページの倍数)。
    Valid(u32, u32),
    /// Windows が拒む範囲と、その最後のエラー。
    Refused(WinError),
    /// 測っていない範囲。
    Unmeasured,
}

/// 見え方を求める写像と範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// 写像の大きさ。
    pub len: u32,
    /// 写像の中の位置と長さ (長さ 0 は終わりまで)。
    pub range: Range<u32>,
    /// ファイルを裏にする写像。
    pub exact: bool,
}

/// 写像 `len` (`exact` ならファイルを裏にする) の、位置 `range.start` から `range.len` バイト (0 は終わりまで) の見え方。
///
/// # 契約
/// - 前: `len` は 0 でない @caller
/// - 後: 位置が 64 KiB の倍数でなければ MAPPED_ALIGNMENT、写像の大きさを越える位置か範囲は ACCESS_DENIED。長さはページへ切り上げ、0 は写像の終わり (ページへ切り上げた終わり) まで (guest/filemap.golden の view.offset*・view.too_long・view.odd_size、guest/filemap2.golden の odd.*)。写像の大きさとページの切り上げの間で終わる範囲は、ファイルを裏にする写像なら ACCESS_DENIED (guest/filemapro.golden の whole.past_end_in_page)、ページファイルの写像は測っていない。揃っていなくて越える位置と、写像の終わりちょうどの位置は測っていない @kani(view_spans_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
#[must_use]
pub const fn span(Window { len, range: Range { start: offset, len: size }, exact }: Window) -> Span {
    let past = offset > len;
    if !offset.is_multiple_of(VIEW_ALIGN) {
        return if past { Span::Unmeasured } else { Span::Refused(MAPPED_ALIGNMENT) };
    }
    if past {
        return Span::Refused(WinError::ACCESS_DENIED);
    }
    if offset == len {
        return Span::Unmeasured;
    }
    let Some(whole) = sake_mem::guest::align_up(len, sake_mem::guest::To(PAGE)) else { return Span::Unmeasured };
    let end = if size == 0 {
        whole
    } else {
        match (Region { base: offset, len: size }).end() {
            Some(end) if end <= len => end,
            Some(end) if end <= whole && !exact => return Span::Unmeasured,
            Some(_) | None => return Span::Refused(WinError::ACCESS_DENIED),
        }
    };
    match sake_mem::guest::align_up(end, sake_mem::guest::To(PAGE)) {
        Some(end) => Span::Valid(offset, Offset { base: end, offset }.back()),
        None => Span::Unmeasured,
    }
}

/// 写像の大きさの決まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    /// 写像の大きさ。
    Valid(u32),
    /// Windows が拒む大きさと、その最後のエラー。
    Refused(WinError),
    /// 扱わない大きさ。
    Unsupported(Kernel32Case),
}

/// ファイルの大きさと、写像に指定した大きさ (0 はファイル全体)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backing {
    /// ファイルの大きさ。
    pub file: u64,
    /// 指定の大きさ。
    pub asked: u64,
}

/// ファイル `file` を裏にする、指定の大きさ `asked` の読むだけの写像の大きさ。
///
/// # 契約
/// - 後: 空のファイルの全体は ERROR_FILE_INVALID、ファイルより大きければ ERROR_NOT_ENOUGH_MEMORY、4 GiB 以上は扱わない、他は指定の大きさ (0 はファイルの大きさ) @test(sake::guests filemapro::the_default_host_matches_windows) @kani(backed_extents_stay_inside_the_file)
#[must_use]
pub const fn extent(Backing { file, asked }: Backing) -> Extent {
    if file == 0 && asked == 0 {
        return Extent::Refused(FILE_INVALID);
    }
    if asked > file {
        return Extent::Refused(WinError::NOT_ENOUGH_MEMORY);
    }
    let len = if asked == 0 { file } else { asked };
    let [a, b, c, d, 0, 0, 0, 0] = len.to_le_bytes() else { return Extent::Unsupported(Kernel32Case::MappingOver4GiB) };
    Extent::Valid(u32::from_le_bytes([a, b, c, d]))
}

/// ファイルを切り詰めようとしたときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// 長さを変えてよい。
    Free,
    /// ERROR_USER_MAPPED_FILE。
    Refused,
    /// 測っていない: 最も大きい写像より長い所までの切り詰め。
    Unmeasured,
}

/// 切り詰めようとするファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Truncation {
    /// 最も大きい写像の大きさ (写像が無ければ `None`)。
    pub held: Option<u32>,
    /// ファイルの大きさ。
    pub file: u64,
    /// 変える先の長さ。
    pub len: u64,
}

/// ファイル `file` を `len` にするとき、最も大きい写像の大きさが `held` なら切り詰めてよいか。
///
/// # 契約
/// - 後: 写像が無いか、縮めないなら Free。写像の大きさより短くするなら Refused、写像を残して縮めるなら Unmeasured (guest/filemapro.golden の shrink・same_size・extend・zero) @test(sake::guests filemapro::the_default_host_matches_windows) @kani(mapped_files_are_not_cut)
#[must_use]
pub const fn cut(Truncation { held, file, len }: Truncation) -> Cut {
    let Some(held) = held else { return Cut::Free };
    let [a, b, c, d] = held.to_le_bytes();
    if len >= file {
        Cut::Free
    } else if len < u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0]) {
        Cut::Refused
    } else {
        Cut::Unmeasured
    }
}

