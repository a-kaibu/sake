//! イメージのページの、最初の書き込みまでの写し (Windows の copy-on-write)。
//!
//! Windows はイメージのページを、書くまで共有の写しとして置き (書ける権限のページは PAGE_WRITECOPY・
//! PAGE_EXECUTE_WRITECOPY と見せ、VirtualProtect で後から書ける権限にしたページも同じ。guest/vprotimg.golden)、最初の書き込み (ゲストの命令でも、関数がゲストのバッファへ書くのでも、同じ値でも) でそのページを
//! 私有の PAGE_READWRITE・PAGE_EXECUTE_READWRITE に変える (guest/imgwrite.golden)。
//!
//! sake はそのページを kome では書いた後の権限で置き、まだ書いていないページをここに覚える。ページへの
//! 最初の書き込みは必ず基準の経路 ([`crate::mem::Memory`]) を通る: 速い経路の表は、書き込みで埋めた頁
//! (その前に基準の経路で書いている) の他は書き込みの側を空けておくからである。基準の経路は書いたページを
//! ここから消す。kome の権限は変えないので、書いた後の速い経路の書き込みは遅くならない。

use std::ops::Range;
use kome::{Access, BackingId, ProcessId, Prot};
use sake_num::Clamped;
use sake_save::Save;

use sake_guestmem::{PAGE, PAGE_BITS};

/// 確定したページの見え方: kome の権限と、書くまでの写しかどうか (`VirtualQuery` の並びを分ける)。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// kome の権限 (写しなら書いた後の権限)。
    pub prot: Prot,
    /// 書くまでの写しか。
    pub copy: bool,
}

/// 書くまでの写しのページの `PAGE_*` (権限 `prot` が実行を許せば PAGE_EXECUTE_WRITECOPY 0x80、
/// そうでなければ PAGE_WRITECOPY 0x08)。
///
/// # 契約
/// - 後: 実行を許せば 0x80、そうでなければ 0x08 @test(sake::guests imgwrite::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub const fn copy_protect(prot: Prot) -> u32 {
    if prot.allows(Access::Execute) { 0x80 } else { 0x08 }
}

/// 置くイメージの基底と、ページごとの置く権限 (置かないページは `None`)。
#[derive(Clone, Copy, Debug)]
pub struct Loaded<'a> {
    /// イメージの基底。
    pub base: u32,
    /// ページの番号の順の権限。
    pub pages: &'a [Option<Prot>],
}

/// 置くときに書き換えた所 (イメージの先頭からの位置と幅)。
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    /// イメージの先頭からの位置。
    pub at: u32,
    /// バイト数。
    pub bytes: u32,
}

/// 権限が同じページの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// 並びの権限。
    pub prot: Option<Prot>,
    /// イメージの先頭からの位置。
    pub offset: u32,
    /// バイト数。
    pub len: u32,
    /// 次の並びの最初のページの番号。
    pub next: usize,
}

/// 置いたばかりのイメージの写しのビットの並び (置くページは全て書くまでの写し)。
///
/// # 契約
/// - 後: 権限のあるページの番号のビットだけが立つ @test(a_patch_leaves_only_untouched_pages_unwritten)
///
/// 篩型で絞らない: ページの表はどの長さでも
#[must_use]
pub fn unwritten(pages: &[Option<Prot>]) -> Vec<u64> {
    let mut bits = vec![0u64; pages.len().div_ceil(64)];
    for (index, prot) in pages.iter().enumerate() {
        if prot.is_some() && let Some(word) = bits.get_mut(index / 64) {
            *word |= 1 << (index % 64);
        }
    }
    bits
}

/// 書き換えた所にかかる書くまでの写しのページを写しから外し、書き込める節のページなら `patched` に足す
/// (基底からのページの先頭)。
///
/// # 契約
/// - 後: 書き換えた所の最初と最後のバイトのページは写しでなく、写しだった書き込める節のページは `patched` に一度だけある @kani(load_touch_marks_writable_pages) @test(a_patch_leaves_only_untouched_pages_unwritten)
/// - 変える: copies, patched
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut [u64], &mut Vec<u32>, Loaded, Patch))]
pub fn touch(copies: &mut [u64], patched: &mut Vec<u32>, Loaded { base, pages }: Loaded<'_>, Patch { at, bytes }: Patch) {
    for byte in [at, at.saturating_add(bytes.saturating_sub(1))] {
        let Ok(index) = usize::try_from(byte / PAGE) else { continue };
        let Some(bits) = copies.get_mut(index / 64) else { continue };
        let bit = 1 << (index % 64);
        if *bits & bit != 0 {
            *bits &= !bit;
            let writable = pages.get(index).copied().flatten().is_some_and(|prot| prot.allows(Access::Write));
            let page = u32::try_from(index).ok().and_then(|index| index.checked_mul(PAGE)).and_then(|offset| base.checked_add(offset));
            if writable && let Some(page) = page {
                patched.push(page);
            }
        }
    }
}

/// `first` 番目のページから始まる、権限が同じ並び。
///
/// # 契約
/// - 拒む: `first` がページの表の外か、位置か長さが 32 ビットに収まらなければ `None`
/// - 後: 並びの位置と長さ (バイト) と、次の並びの最初のページの番号 @test(runs_cover_every_page_once)
///
/// 篩型で絞らない: ページの表はどの長さでも
#[must_use]
pub fn run_from(pages: &[Option<Prot>], first: usize) -> Option<Run> {
    let prot = *pages.get(first)?;
    let count = pages.iter().skip(first).take_while(|page| **page == prot).count();
    let bytes = |count: usize| u32::try_from(count).ok()?.checked_mul(PAGE);
    Some(Run { prot, offset: bytes(first)?, len: bytes(count)?, next: first.saturating_add(count) })
}

/// 一つのイメージの写しのページ。
#[derive(Save, Clone, Debug, PartialEq, Eq)]
struct Image {
    #[save(1)]
    process: ProcessId,
    /// イメージの内容の実体 (先頭がイメージの基底)。
    #[save(2)]
    backing: BackingId,
    /// イメージの基底。
    #[save(3)]
    base: u32,
    /// ページごとの、まだ書いていない写しか (ビットの並び、ページの番号の順)。
    #[save(4)]
    unwritten: Vec<u64>,
}

impl Image {
    /// `index` 番目のページがまだ書いていない写しか。
    fn has(&self, index: usize) -> bool {
        self.unwritten.get(index / 64).is_some_and(|word| word >> (index % 64) & 1 != 0)
    }
}

/// まだ書いていない写しのページ (イメージごと)。書き込みのたびに引くので、木ではなくイメージの並びと
/// ページのビットで持つ (イメージは数えるほどしか無い)。
#[derive(Save, Clone, Debug, Default, PartialEq, Eq)]
pub struct Copies {
    #[save(1)]
    images: Vec<Image>,
}

impl Copies {
    /// `process` の、基底 `base`・内容の実体 `backing` のイメージの書くまでの写しのページ (`unwritten` の
    /// ビットが立ったページの番号) を覚える。写しのページが無ければ何も覚えない。
    ///
    /// # 契約
    /// - 前: 立ったビットのページはイメージの置いたページ @caller
    /// - 後: そのページは書いていない写し @test(sake::guests imgwrite::the_default_host_matches_windows)
    /// - 変える: self.images
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, ProcessId, BackingId, u32, Vec<u64>))]
    pub fn defer(&mut self, process: ProcessId, backing: BackingId, base: u32, unwritten: Vec<u64>) {
        if unwritten.iter().any(|bits| *bits != 0) {
            self.images.push(Image { process, backing, base, unwritten });
        }
    }

    /// 実体 `backing` の `offset` から `len` バイトへ書いた。
    ///
    /// # 契約
    /// - 後: 範囲にかかるページは書いていない写しでない @test(sake::guests imgwrite::the_default_host_matches_windows) @test(sake::translated_api translated_api::the_imgwrite_scenario_translated_matches_windows)
    /// - 変える: self.images
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, BackingId, u64, usize))]
    pub fn wrote(&mut self, backing: BackingId, offset: u64, len: usize) {
        let Some(image) = self.images.iter_mut().find(|image| image.backing == backing) else { return };
        let first = offset >> PAGE_BITS;
        let last = offset.saturating_add(u64::clamped(len.saturating_sub(1))) >> PAGE_BITS;
        for page in first..=last {
            let Ok(index) = usize::try_from(page) else { return };
            if let Some(bits) = image.unwritten.get_mut(index / 64) {
                *bits &= !(1 << (index % 64));
            }
        }
    }

    /// `range` の先頭のページが書いていない写しかと、その答えが同じまま続く終わり (`range` の終わりで切る)。
    ///
    /// # 契約
    /// - 前: `range` の先頭はページの境 @caller
    /// - 後: 先頭が書いていない写しなら、そこから続く書いていない写しのページの終わり。そうでなければ次の書いていない写しのページの先頭。どちらも `range` の終わりで切る @test(sake::guests imgwrite::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn unwritten_run(&self, process: ProcessId, &Range { start: at, end }: &Range<u32>) -> (bool, u32) {
        let Some(image) = self.images.iter().find(|image| image.process == process && at >= image.base && at.wrapping_sub(image.base) / PAGE < pages(image)) else {
            return (false, end);
        };
        let index = |addr: u32| usize::clamped(addr.wrapping_sub(image.base) / PAGE);
        let head = image.has(index(at));
        let mut next = at;
        while next < end && image.has(index(next)) == head && index(next) < usize::clamped(pages(image)) {
            next = next.saturating_add(PAGE);
        }
        (head, next.min(end))
    }

    /// `process` のページを全て忘れる (プロセスのアドレス空間が無くなった)。
    ///
    /// # 契約
    /// - 後: `process` のイメージが表に無い @test(sake::guests imgwrite::the_default_host_matches_windows)
    /// - 変える: self.images
    pub fn forget(&mut self, process: ProcessId) {
        self.images.retain(|image| image.process != process);
    }
}

/// イメージの表が覚えられるページの数 (ビットの数)。
fn pages(image: &Image) -> u32 {
    u32::clamped(image.unwritten.len().saturating_mul(64))
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
