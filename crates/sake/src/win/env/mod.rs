//! 互換層が一度の処理で使う、ランタイムの他の部分 (レビュー c874c9f §3.3)。
//!
//! 互換層の API は kome・ホスト・出力を直に使う。メモリの実体の表・領域・まだ出していない要求は
//! private な欄で、互換層はここの操作 (メモリへのアクセス、確保・予約・置く・外す・権限、要求を足す)
//! だけで触れる。実体の表と領域を別々に書き換えて速い経路の表とずれる誤りは、この module の外では
//! 書けない。

pub mod abi;
mod viewer;

use sake_kernel32_core::memory::regions::page_of;
use sake_ordered::BTreeMap;
use kome::{BackingId, BackingOffset, GuestRange, IoId, Kernel, MapGen, MapSource, ProcessId, Prot, Resource};
use sake_guestmem::region::Region;

use super::Outgoing;
use crate::end::{Broken, End, or_limit};
use crate::guest::Va;
use crate::host::Uncounted;
use crate::mem::{Backings, Memory, OutOfHostMemory};
use crate::win::kernel32::wait::Started;
mod memory;

/// 互換層が一度の処理で使う、ランタイムの他の部分。
pub struct Env<'a> {
    /// 共通カーネル。
    pub kernel: &'a mut Kernel,
    /// メモリの実体の表。互換層は [`Env::mem`]・[`Env::commit`] などの操作でだけ変える。
    backings: &'a mut Backings,
    /// メモリの内容を置く領域 (実行器が作り、実行統括が持つ)。互換層は直に読み書きしない。
    region: &'a mut dyn Region,
    /// ホストのその場で答える部分 (記憶域の名前空間と時計)。読み書きは kome の I/O 要求 ([`Env::send`]) を通し、
    /// 転送は実行統括だけが始めるので、ここからは型の上で呼べない。
    ///
    /// ```compile_fail,E0599
    /// fn bypass(env: &mut sake::win::Env<'_>, ticket: sake::host::Ticket, transfer: sake::host::Transfer, now: kome::Instant) {
    ///     env.host.submit(ticket, transfer, now);
    /// }
    /// ```
    pub host: &'a mut dyn crate::host::Immediate,
    /// まだホストへ出していない要求の中身。互換層は [`Env::send`] で足すだけ。
    outgoing: &'a mut BTreeMap<IoId, Outgoing>,
    /// まだホストへ知らせていない、写した画素の数。互換層は [`Env::drew`] で足すだけ。
    drawn: &'a mut Uncounted,
    /// まだホストへ渡していない出力 (音と画面)。
    pub outputs: &'a mut Vec<crate::host::Output>,
}

impl Env<'_> {
    /// 時間を区切る待ちを今から数え始める時刻: ホストの今 (kome の時刻より前にはしない)。
    ///
    /// # 契約
    /// - 後: ホストの今と kome の今の遅い方 @test(sake::sleeptime a_sleep_counts_from_the_call_however_old_the_last_clock_reading_is)
    pub fn started(&mut self) -> Started {
        Started(self.host.now().max(self.kernel.now()))
    }
}

/// ページを直してからやり直せば通る、ゲストのアクセスの失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Repair {
    /// 書き込み時の複製のページを写す。
    Copy(kome::GuestAddr),
    /// まだ置いていない関数の入口のページを置く。
    Gate(kome::GuestAddr),
}

impl Repair {
    /// kome から見た失敗 `fault` の直し方。
    ///
    /// # 契約
    /// - 拒む: 直せない失敗なら `None`
    /// - 後: 書き込み時の複製は `Copy`、関数の入口の範囲の何も無いページは `Gate` @test(only_copies_and_entries_are_repaired)
    pub(crate) fn of(fault: kome::MemFault) -> Option<Repair> {
        match fault.kind() {
            kome::MemFaultKind::CopyOnWrite => Some(Repair::Copy(fault.addr())),
            kome::MemFaultKind::Unmapped => crate::win::kernel32::vm::is_gate(fault.addr()).then(|| Repair::Gate(fault.addr())),
            kome::MemFaultKind::Reserved | kome::MemFaultKind::Denied | kome::MemFaultKind::Guarded => None,
        }
    }
}

/// ページを直してアクセスをやり直す回数の上限 (32 ビットの空間のページの数)。
const REPAIRS: u32 = 1 << 20;

impl<'a> Env<'a> {
    /// 実行統括が持つ部分を互換層へ貸す。
    ///
    /// # 契約
    /// - 後: 渡したものを貸す環境 @test(sake::headless the_default_host_matches_windows)
    pub fn new(
        kernel: &'a mut Kernel,
        backings: &'a mut Backings,
        region: &'a mut dyn Region,
        host: &'a mut dyn crate::host::Immediate,
        outgoing: &'a mut BTreeMap<IoId, Outgoing>,
        drawn: &'a mut Uncounted,
        outputs: &'a mut Vec<crate::host::Output>,
    ) -> Env<'a> {
        Env { kernel, backings, region, host, outgoing, drawn, outputs }
    }

    /// ゲストの代わりに画素 `pixels` 個を写したことを、次に命令の数と一緒にホストへ知らせる。
    ///
    /// # 契約
    /// - 後: 次の [`crate::host::Clock::ran`] の仕事に `pixels` を足す @test(drawn_pixels_are_reported_once)
    #[flux_rs::spec(fn(&mut Self, u64))]
    pub const fn drew(&mut self, pixels: u64) {
        self.drawn.drew(pixels);
    }

    /// 写しのページの表。
    ///
    /// # 契約
    /// - 後: 写しのページの表 @test(sake::guests imgwrite::the_default_host_matches_windows)
    #[must_use]
    pub const fn copies(&self) -> &crate::copies::Copies {
        self.backings.copies()
    }

    /// `process` の、基底 `base`・内容の実体 `backing` のイメージの書くまでの写しのページ (立ったビット) を覚える。
    ///
    /// # 契約
    /// - 前: 立ったビットのページはイメージの置いたページ @caller
    /// - 後: そのページは書いていない写し @test(sake::guests imgwrite::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, ProcessId, BackingId, u32, Vec<u64>))]
    pub fn defer_copies(&mut self, process: ProcessId, backing: BackingId, base: u32, unwritten: Vec<u64>) {
        self.backings.defer_copies(process, backing, base, unwritten);
    }

    /// `process` の `range` の権限を `prot` にする (速い経路の表へも知らせる)。
    ///
    /// # 契約
    /// - 拒む: kome の `protect` が拒めばそれ (何も変えない) @test(sake::headless the_default_host_matches_windows)
    /// - 後: kome の `protect` の後と同じで、速い経路の表へ知らせた @test(sake::headless the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::memory memory::accesses_are_whole_or_change_nothing)
    pub fn protect(&mut self, process: ProcessId, range: GuestRange, prot: Prot) -> Result<MapGen, kome::Error> {
        self.backings.protect(self.kernel, process, range, prot)
    }

    /// kome が作った実体 `backing` (`len` バイト) を領域に置き、`contents` で埋める。
    ///
    /// # 契約
    /// - 拒む: 置けなければ `OutOfHostMemory` (何も変えない)。置いた後で埋められなければ偽
    /// - 後: 実体を領域に置き、先頭から `contents` を写す @test(sake::guests image::the_default_host_matches_windows)
    /// - 失敗: 変えうる self.backings, self.region — 置いた後で埋められない @test(sake::dll dll::any_damaged_library_keeps_the_runtime_whole)
    #[flux_rs::spec(fn(&mut Self, BackingId, u64, &[u8]) -> Result<bool, OutOfHostMemory>)]
    pub fn fill(&mut self, backing: BackingId, len: u64, contents: &[u8]) -> Result<bool, OutOfHostMemory> {
        self.backings.insert(self.region, backing, len)?;
        Ok(self.backings.fill(self.region, backing, contents))
    }

    /// 写像の実体 `backing` の `offset` から `data` を書く。実体の外へ出るなら偽。
    ///
    /// # 契約
    /// - 後: 実体の中なら `data` を書いて頁の書き込みを数え真、外へ出れば何もせず偽 @test(sake::guests filemapro::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, BackingId, u64, &[u8]) -> bool)]
    pub fn write_shared(&mut self, backing: BackingId, offset: u64, data: &[u8]) -> bool {
        self.backings.write(self.region, backing, offset, data)
    }

    /// まだホストへ出していない要求 `io` の中身を覚える (実行統括が kome の発行の後にホストへ出す)。
    ///
    /// # 契約
    /// - 後: `io` の中身を覚える @test(sake::headless the_default_host_matches_windows)
    pub fn send(&mut self, io: IoId, outgoing: Outgoing) {
        self.outgoing.insert(io, outgoing);
    }
}

#[cfg(test)]
mod tests {
    use super::Repair;
    use kome::{GuestAddr, MemFault, MemFaultKind};

    /// 直すのは書き込み時の複製と、関数の入口の範囲の何も無いページだけ。
    #[test]
    fn only_copies_and_entries_are_repaired() {
        let entry = GuestAddr::new(u64::from(crate::win::GATE_FIRST));
        let below = GuestAddr::new(u64::from(crate::win::USER_LAST));
        let of = |addr, kind| Repair::of(MemFault::new(addr, kind));
        assert_eq!(of(below, MemFaultKind::CopyOnWrite), Some(Repair::Copy(below)));
        assert_eq!(of(entry, MemFaultKind::Unmapped), Some(Repair::Gate(entry)));
        assert_eq!(of(below, MemFaultKind::Unmapped), None);
        for kind in [MemFaultKind::Reserved, MemFaultKind::Denied, MemFaultKind::Guarded] {
            assert_eq!(of(entry, kind), None);
        }
    }
}
