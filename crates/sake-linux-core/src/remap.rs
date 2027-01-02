//! madvise(2)・msync(2)・mremap(2) の引数の判断。範囲に何があるかは呼ぶ側が見る。

use core::ops::Range;

use crate::errno::Errno;
use crate::robust::Width;

/// ページの大きさ。
const PAGE: u64 = 4096;

/// `MREMAP_MAYMOVE`・`MREMAP_FIXED`・`MREMAP_DONTUNMAP`。
const MAY_MOVE: u64 = 1;
const FIXED: u64 = 2;
const KEEP: u64 = 4;

/// `MS_ASYNC`・`MS_INVALIDATE`・`MS_SYNC`。
const ASYNCHRONOUS: u32 = 1;
/// `MS_INVALIDATE`。
pub const INVALIDATE: u32 = 2;
const SYNCHRONOUS: u32 = 4;

/// `madvise` が範囲に付ける指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hinted {
    /// 読み方の指定を外す (`MADV_NORMAL`)。
    Normal,
    /// `MADV_RANDOM`。
    Random,
    /// `MADV_SEQUENTIAL`。
    Sequential,
    /// `MADV_MERGEABLE`。
    Mergeable,
    /// `MADV_UNMERGEABLE`。
    Unmergeable,
    /// `MADV_HUGEPAGE`。
    HugeWanted,
    /// `MADV_NOHUGEPAGE`。
    HugeUnwanted,
    /// `MADV_DONTDUMP`。
    Undumped,
    /// `MADV_DODUMP`。
    Dumped,
    /// `MADV_DONTFORK`。
    DontFork,
    /// `MADV_DOFORK`。
    DoFork,
    /// `MADV_WIPEONFORK`。
    WipeOnFork,
    /// `MADV_KEEPONFORK`。
    KeepOnFork,
}

/// madvise の番号がメモリにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    /// 使い方の予告。ゲストから見える内容は変わらない。
    Hint,
    /// `/proc/<番号>/smaps` の `VmFlags` に出る指定。
    Mark(Hinted),
    /// 内容を捨てる (`MADV_DONTNEED`)。
    Discard,
    /// 足りなくなったら捨ててよい (`MADV_FREE`)。無名の自分だけの所に限る。
    Lazy,
    /// root だけができる (`MADV_HWPOISON`・`MADV_SOFT_OFFLINE`)。
    Privileged,
    /// sake が持たない働き (ファイルに穴を空ける指定、先にページを置く指定)。
    Unheld,
}

/// madvise の番号。
///
/// # 契約
/// - 拒む: 知らない番号は EINVAL
/// - 後: その番号の働き @test(sake-linux-core remap::tests::advices_are_those_of_linux)
pub const fn advice(number: u32) -> Result<Advice, Errno> {
    match number {
        0 => Ok(Advice::Mark(Hinted::Normal)),
        1 => Ok(Advice::Mark(Hinted::Random)),
        2 => Ok(Advice::Mark(Hinted::Sequential)),
        12 => Ok(Advice::Mark(Hinted::Mergeable)),
        13 => Ok(Advice::Mark(Hinted::Unmergeable)),
        14 => Ok(Advice::Mark(Hinted::HugeWanted)),
        15 => Ok(Advice::Mark(Hinted::HugeUnwanted)),
        16 => Ok(Advice::Mark(Hinted::Undumped)),
        17 => Ok(Advice::Mark(Hinted::Dumped)),
        10 => Ok(Advice::Mark(Hinted::DontFork)),
        11 => Ok(Advice::Mark(Hinted::DoFork)),
        18 => Ok(Advice::Mark(Hinted::WipeOnFork)),
        19 => Ok(Advice::Mark(Hinted::KeepOnFork)),
        3 | 20..=21 => Ok(Advice::Hint),
        4 | 24 => Ok(Advice::Discard),
        8 => Ok(Advice::Lazy),
        100 | 101 => Ok(Advice::Privileged),
        9 | 22 | 23 | 25 => Ok(Advice::Unheld),
        _ => Err(Errno::Invalid),
    }
}

/// 幅 `word` の `unsigned long` で表せる最も大きな値。
const fn most(word: Width) -> u64 {
    match word {
        Width::Narrow => 0xFFFF_FFFF,
        Width::Long => u64::MAX,
    }
}

/// ページの境へ切り上げた長さ。Linux の `PAGE_ALIGN` の通り、幅を溢れれば 0 へ回る。
const fn pages(length: u64, word: Width) -> u64 {
    length.wrapping_add(PAGE - 1) & !(PAGE - 1) & most(word)
}

/// `at` から `length` バイトの終わり。幅 `word` で表せなければ `None`。
fn ending(Stretch { at, length }: Stretch, word: Width) -> Option<u64> {
    at.checked_add(length).filter(|end| *end <= most(word))
}

/// 番地と長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    /// 先頭の番地。
    pub at: u64,
    /// 長さ。
    pub length: u64,
}

/// madvise の範囲。
///
/// # 契約
/// - 拒む: 番地がページの境でない、長さを切り上げると 0 へ回る、終わりが表せないなら EINVAL
/// - 後: 切り上げた範囲 (長さ 0 なら空) @test(sake-linux-core remap::tests::ranges_are_whole_pages)
pub fn advised(Stretch { at, length }: Stretch, word: Width) -> Result<Range<u64>, Errno> {
    let rounded = pages(length, word);
    let end = ending(Stretch { at, length: rounded }, word).filter(|_| at.is_multiple_of(PAGE) && (rounded != 0 || length == 0));
    end.map(|end| at..end).ok_or(Errno::Invalid)
}

/// msync の範囲。
///
/// # 契約
/// - 拒む: 知らない旗、ASYNC と SYNC の両方、境でない番地は EINVAL、終わりが表せなければ ENOMEM
/// - 後: 切り上げた範囲 @test(sake-linux-core remap::tests::ranges_are_whole_pages)
pub fn synced(Stretch { at, length }: Stretch, flags: u32, word: Width) -> Result<Range<u64>, Errno> {
    let both = flags & (ASYNCHRONOUS | SYNCHRONOUS) == ASYNCHRONOUS | SYNCHRONOUS;
    if flags & !(ASYNCHRONOUS | INVALIDATE | SYNCHRONOUS) != 0 || both || !at.is_multiple_of(PAGE) {
        return Err(Errno::Invalid);
    }
    let end = ending(Stretch { at, length: pages(length, word) }, word);
    end.map(|end| at..end).ok_or(Errno::NoMemory)
}

/// mremap の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 今の番地と長さ。
    pub old: Stretch,
    /// 新しい長さ。
    pub length: u64,
    /// 旗。
    pub flags: u64,
    /// `MREMAP_FIXED` の行き先。
    pub to: u64,
}

/// 確かめ終えた mremap。長さはページの境。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remap {
    /// 今の番地と長さ (0 なら、分け合う所の写し)。
    pub old: Stretch,
    /// 新しい長さ (0 でない)。
    pub length: u64,
    /// どこへ置くか。
    pub place: Place,
}

/// mremap の行き先の決まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// 今の所でだけ。
    Here,
    /// 伸ばせなければ、空いた所へ。
    Anywhere,
    /// この番地へ。
    At(u64),
    /// 元の範囲を残して、他へ (`MREMAP_DONTUNMAP`)。
    Beside,
}

/// ゲストの番地の幅と、利用者の番地の終わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// 語の幅。
    pub word: Width,
    /// 利用者の番地の終わり。
    pub end: u64,
}

/// mremap の引数を、Linux の順に確かめる。
///
/// # 契約
/// - 拒む: 知らない旗、MAYMOVE の無い FIXED と DONTUNMAP、長さを変える DONTUNMAP、境でない番地、長さ 0、利用者の番地を超える行き先、元と重なる行き先は EINVAL
/// - 後: 切り上げた長さと行き先の決まり @test(sake-linux-core remap::tests::moves_are_checked_as_linux_does)
pub const fn remapped(Asked { old, length, flags, to }: Asked, Bounds { word, end }: Bounds) -> Result<Remap, Errno> {
    let (may_move, fixed, keep) = (flags & MAY_MOVE != 0, flags & FIXED != 0, flags & KEEP != 0);
    let unknown = flags & !(MAY_MOVE | FIXED | KEEP) != 0;
    if unknown || (fixed && !may_move) || (keep && (!may_move || old.length != length)) || !old.at.is_multiple_of(PAGE) {
        return Err(Errno::Invalid);
    }
    let old = Stretch { at: old.at, length: pages(old.length, word) };
    let length = pages(length, word);
    if length == 0 {
        return Err(Errno::Invalid);
    }
    if fixed || keep {
        if !to.is_multiple_of(PAGE) || length > end || to > end.saturating_sub(length) {
            return Err(Errno::Invalid);
        }
        if fixed && to < old.at.saturating_add(old.length) && old.at < to.saturating_add(length) {
            return Err(Errno::Invalid);
        }
    }
    let place = match (keep, fixed, may_move) {
        (true, _, _) => Place::Beside,
        (false, true, _) => Place::At(to),
        (false, false, true) => Place::Anywhere,
        (false, false, false) => Place::Here,
    };
    Ok(Remap { old, length, place })
}

/// `PROT_READ`・`PROT_WRITE`・`PROT_EXEC`・`PROT_SEM`。
const RIGHTS: u32 = 0b1111;
/// `PROT_GROWSDOWN` と `PROT_GROWSUP`。
const GROWSDOWN: u32 = 0x0100_0000;
const GROWSUP: u32 = 0x0200_0000;

/// mprotect の範囲を伸びる端まで広げるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Growth {
    /// 頼んだ範囲だけ。
    Stays,
    /// `PROT_GROWSDOWN` か `PROT_GROWSUP`。
    Grows,
}

/// 権限を替える範囲。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protecting {
    /// ページへ切り上げた範囲。
    pub range: Range<u64>,
    /// 端の旗を除いた権限の旗。
    pub rights: u32,
    /// 端の旗。
    pub growth: Growth,
}

/// mprotect(2) の引数 (`at` は札を外した番地)。長さ 0 は何もしないので `None`。
///
/// # 契約
/// - 拒む: 両方の端の旗、境でない番地、知らない権限は EINVAL、切り上げた終わりが表せなければ ENOMEM
/// - 後: 切り上げた範囲と権限 @test(sake-linux-core remap::tests::protections_are_checked_in_order)
pub fn protecting(Stretch { at, length }: Stretch, rights: u64) -> Result<Option<Protecting>, Errno> {
    let low = u32::from_le_bytes(*rights.to_le_bytes().first_chunk().ok_or(Errno::Invalid)?);
    let growing = low & (GROWSDOWN | GROWSUP);
    if growing == GROWSDOWN | GROWSUP || !at.is_multiple_of(PAGE) {
        return Err(Errno::Invalid);
    }
    if length == 0 {
        return Ok(None);
    }
    let end = length.checked_next_multiple_of(PAGE).and_then(|rounded| at.checked_add(rounded)).ok_or(Errno::NoMemory)?;
    if u64::from(low) != rights || low & !growing & !RIGHTS != 0 {
        return Err(Errno::Invalid);
    }
    let growth = if growing == 0 { Growth::Stays } else { Growth::Grows };
    Ok(Some(Protecting { range: at..end, rights: low & !growing, growth }))
}

#[cfg(test)]
mod tests;
