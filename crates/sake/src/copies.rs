//! イメージの書き込める節のページの、最初の書き込みまでの写し (Windows の copy-on-write)。
//!
//! Windows はイメージの書き込める節を、書くまで共有の写し (PAGE_WRITECOPY・PAGE_EXECUTE_WRITECOPY) として
//! 置き、最初の書き込み (ゲストの命令でも、関数がゲストのバッファへ書くのでも) でそのページを私有の
//! PAGE_READWRITE・PAGE_EXECUTE_READWRITE に変える (guest/imgwrite.golden)。
//!
//! sake はそのページを kome では書き込みを除いた権限で置き、ここに書いた後の権限を覚える。基準の経路
//! ([`crate::mem::Memory`]) は、ここにあるページへの書き込みを許して「書いた」に移し、メモリへのアクセスを
//! 終えた所 ([`crate::mem::Backings::settle_copies`]) で kome の権限を書いた後の権限に戻す。書いた後は
//! 速い経路の表がそのページへ直に書ける。

use std::collections::BTreeMap;

use kome::{Access, ProcessId, Prot};

/// ページの大きさ (kome の頁と同じ)。
const PAGE: u32 = 0x1000;

/// 確定したページの見え方: kome の権限と、書くまでの写しかどうか (`VirtualQuery` の並びを分ける)。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// kome の権限。
    pub prot: Prot,
    /// 書くまでの写しか。
    pub copy: bool,
}

/// 書くまでの写しのページの `PAGE_*` (kome の権限 `prot` が実行を許せば PAGE_EXECUTE_WRITECOPY 0x80、
/// そうでなければ PAGE_WRITECOPY 0x08)。
///
/// # 契約
/// - 前: なし
/// - 後: 実行を許せば 0x80、そうでなければ 0x08 @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
#[must_use]
pub const fn copy_protect(prot: Prot) -> u32 {
    if prot.allows(Access::Execute) { 0x80 } else { 0x08 }
}

/// 写しのページの表。
#[derive(Default)]
pub struct Copies {
    /// まだ書いていないページ (プロセス、ページの先頭) と、書いた後の権限。
    unwritten: BTreeMap<(ProcessId, u32), Prot>,
    /// 書いたが、kome の権限をまだ書いた後の権限へ戻していないページ。
    written: BTreeMap<(ProcessId, u32), Prot>,
}

/// 書いた後の権限 `prot` のページを、書くまで kome に置く権限 (書き込みを除き、読める)。
///
/// # 契約
/// - 前: なし
/// - 後: 読めて書けず、実行できるのは `prot` が実行を許すときだけの権限 @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
#[must_use]
pub const fn shared(prot: Prot) -> Prot {
    Prot::READ.with_if(Access::Execute, prot.allows(Access::Execute))
}

impl Copies {
    /// `process` の `page` から始まるページを、書くまでの写しとして覚える。書いた後の権限は `prot`。
    ///
    /// # 契約
    /// - 前: `page` は kome に [`shared`] の権限で置いたページの先頭 @caller
    /// - 後: そのページは書いていない写しで、書いた後の権限は `prot` @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
    /// - 変える: self.unwritten, self.written
    pub fn defer(&mut self, process: ProcessId, page: u32, prot: Prot) {
        self.written.remove(&(process, page));
        self.unwritten.insert((process, page), prot);
    }

    /// `addr` を含むページが写しなら、書いた後の権限 (書いたが kome の権限を戻していないページも)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 写しでないページは `None`
    /// - 後: 写しのページなら書いた後の権限 @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
    #[must_use]
    pub fn target(&self, process: ProcessId, addr: u32) -> Option<Prot> {
        let key = (process, addr & !(PAGE - 1));
        self.unwritten.get(&key).or_else(|| self.written.get(&key)).copied()
    }

    /// `addr` を含むページへ書いた。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 書いていない写しのページなら「書いた」へ移す。他は何もしない @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
    /// - 変える: self.unwritten, self.written
    pub fn wrote(&mut self, process: ProcessId, addr: u32) {
        let key = (process, addr & !(PAGE - 1));
        if let Some(prot) = self.unwritten.remove(&key) {
            self.written.insert(key, prot);
        }
    }

    /// `at` のページが書いていない写しかと、その答えが同じまま続く終わり (`end` で切る)。
    ///
    /// # 契約
    /// - 前: `at` はページの先頭 @caller
    /// - 後: `at` が書いていない写しなら、そこから続く書いていない写しのページの終わり。そうでなければ次の書いていない写しのページの先頭。どちらも `end` で切る @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
    #[must_use]
    pub fn unwritten_run(&self, process: ProcessId, at: u32, end: u32) -> (bool, u32) {
        if self.unwritten.contains_key(&(process, at)) {
            let mut next = at;
            for (&(owner, page), _) in self.unwritten.range((process, at)..) {
                if owner != process || page != next || next >= end {
                    break;
                }
                next = next.saturating_add(PAGE);
            }
            return (true, next.min(end));
        }
        match self.unwritten.range((process, at)..).next() {
            Some((&(owner, page), _)) if owner == process => (false, page.min(end)),
            _ => (false, end),
        }
    }

    /// kome の権限を戻すページ (書いたページ) を取り出す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 書いたページとその書いた後の権限 (昇順) を返し、表から消す @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
    /// - 変える: self.written
    pub fn take_written(&mut self) -> Vec<((ProcessId, u32), Prot)> {
        core::mem::take(&mut self.written).into_iter().collect()
    }

    /// `process` のページを全て忘れる (プロセスのアドレス空間が無くなった)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `process` のページが表に無い @test(sake::imgwrite imgwrite::the_default_host_matches_windows)
    /// - 変える: self.unwritten, self.written
    pub fn forget(&mut self, process: ProcessId) {
        self.unwritten.retain(|(owner, _), _| *owner != process);
        self.written.retain(|(owner, _), _| *owner != process);
    }
}
