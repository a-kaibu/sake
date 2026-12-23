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

use kome::{Access, BackingId, ProcessId, Prot};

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
#[flux_rs::spec(fn(Prot) -> u32)]
pub const fn copy_protect(prot: Prot) -> u32 {
    if prot.allows(Access::Execute) { 0x80 } else { 0x08 }
}

/// 一つのイメージの写しのページ。
struct Image {
    process: ProcessId,
    /// イメージの内容の実体 (先頭がイメージの基底)。
    backing: BackingId,
    /// イメージの基底。
    base: u32,
    /// ページごとの、まだ書いていない写しか (ビットの並び、ページの番号の順)。
    unwritten: Vec<u64>,
}

impl Image {
    /// `index` 番目のページがまだ書いていない写しか。
    ///
    /// # 契約
    /// - 後: そのページのビットが立っているか (表の外は偽)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, usize) -> bool)]
    fn has(&self, index: usize) -> bool {
        self.unwritten.get(index / 64).is_some_and(|word| word >> (index % 64) & 1 != 0)
    }
}

/// まだ書いていない写しのページ (イメージごと)。書き込みのたびに引くので、木ではなくイメージの並びと
/// ページのビットで持つ (イメージは数えるほどしか無い)。
#[derive(Default)]
pub struct Copies {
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
        let last = offset.saturating_add(u64::try_from(len.saturating_sub(1)).unwrap_or(u64::MAX)) >> PAGE_BITS;
        for page in first..=last {
            let Ok(index) = usize::try_from(page) else { return };
            if let Some(bits) = image.unwritten.get_mut(index / 64) {
                *bits &= !(1 << (index % 64));
            }
        }
    }

    /// `at` のページが書いていない写しかと、その答えが同じまま続く終わり (`end` で切る)。
    ///
    /// # 契約
    /// - 前: `at` はページの先頭 @caller
    /// - 後: `at` が書いていない写しなら、そこから続く書いていない写しのページの終わり。そうでなければ次の書いていない写しのページの先頭。どちらも `end` で切る @test(sake::guests imgwrite::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, ProcessId, u32, u32) -> (bool, u32))]
    pub fn unwritten_run(&self, process: ProcessId, at: u32, end: u32) -> (bool, u32) {
        let Some(image) = self.images.iter().find(|image| image.process == process && at >= image.base && at.wrapping_sub(image.base) / PAGE < pages(image)) else {
            return (false, end);
        };
        let index = |addr: u32| usize::try_from(addr.wrapping_sub(image.base) / PAGE).unwrap_or(usize::MAX);
        let head = image.has(index(at));
        let mut next = at;
        while next < end && image.has(index(next)) == head && index(next) < usize::try_from(pages(image)).unwrap_or(usize::MAX) {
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
///
/// # 契約
/// - 後: ビットの並びの長さの 64 倍 (上限で止まる)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Image) -> u32)]
fn pages(image: &Image) -> u32 {
    u32::try_from(image.unwritten.len().saturating_mul(64)).unwrap_or(u32::MAX)
}
