//! 読み方の予告 (posix_fadvise(2)) と、ファイルの間の写し (copy_file_range(2)) の引数の判断。

use crate::errno::Errno;

/// 一番大きい予告の番号 (`POSIX_FADV_NOREUSE`)。
const LAST_ADVICE: u32 = 5;
/// 一度の呼び出しで写す最も長い長さ (`MAX_RW_COUNT`)。
const MOST: u64 = 0x7FFF_F000;

/// 予告の番号と範囲の長さ。
///
/// # 契約
/// - 拒む: 長さが負か、知らない番号なら EINVAL
/// - 後: 受け付ける @test(sake-linux-core advice::tests::only_the_known_advices_are_taken)
pub const fn advised(length: i64, advice: u32) -> Result<(), Errno> {
    if length < 0 || advice > LAST_ADVICE { Err(Errno::Invalid) } else { Ok(()) }
}

/// 写し 1 回の、写す元と先の始まりと、頼んだ長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 写す元の位置。
    pub from: i64,
    /// 写す先の位置。
    pub to: i64,
    /// 頼んだ長さ。
    pub length: u64,
}

/// 長さ `size` の元から写す長さ。`same` は元と先が同じファイルか。確かめる順は Linux の `generic_copy_file_checks` と
/// `rw_verify_area` の通り。
///
/// # 契約
/// - 拒む: 位置と長さの和が符号なしの 64 ビットを超えれば EOVERFLOW、同じファイルの重なる範囲と、負の位置か表せない終わりは EINVAL
/// - 後: 元の終わりまでと `MOST` に縮めた長さ @test(sake-linux-core advice::tests::copies_stop_at_the_end_and_never_overlap)
pub fn copied(span: Span, size: u64, same: bool) -> Result<u64, Errno> {
    let Span { from, to, length } = span;
    // (負の位置は、符号なしでは大きな位置)
    let (start, target) = (from.cast_unsigned(), to.cast_unsigned());
    if start.checked_add(length).is_none() || target.checked_add(length).is_none() {
        return Err(Errno::Overflow);
    }
    let length = length.min(size.saturating_sub(start)).min(MOST);
    if same && start < target.saturating_add(length) && target < start.saturating_add(length) {
        return Err(Errno::Invalid);
    }
    let fits = |at: i64| at >= 0 && at.checked_add_unsigned(length).is_some();
    if fits(from) && fits(to) { Ok(length) } else { Err(Errno::Invalid) }
}

#[cfg(test)]
mod tests;
