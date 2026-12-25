//! 互換層が一度の処理で使う、ランタイムの他の部分 (レビュー c874c9f §3.3)。
//!
//! 互換層の API は kome・ホスト・出力を直に使う。メモリの実体の表・領域・まだ出していない要求は
//! private な欄で、互換層はここの操作 (メモリへのアクセス、確保・予約・置く・外す・権限、要求を足す)
//! だけで触れる。実体の表と領域を別々に書き換えて速い経路の表とずれる誤りは、この module の外では
//! 書けない。

pub(crate) mod abi;

use std::collections::BTreeMap;

use kome::{BackingId, BackingOffset, GuestRange, IoId, Kernel, MapGen, MapSource, ProcessId, Prot, Resource};
use sake_guestmem::region::Region;

use super::Outgoing;
use crate::end::{Broken, End, or_limit};
use crate::guest::Va;
use crate::host::Drawn;
use crate::mem::{Backings, Memory, OutOfHostMemory};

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
    drawn: &'a mut Drawn,
    /// まだホストへ渡していない出力 (音と画面)。
    pub outputs: &'a mut Vec<crate::host::Output>,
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
    /// - 変える: backings, drawn, host, kernel, outgoing, outputs, region
    pub fn new(
        kernel: &'a mut Kernel,
        backings: &'a mut Backings,
        region: &'a mut dyn Region,
        host: &'a mut dyn crate::host::Immediate,
        outgoing: &'a mut BTreeMap<IoId, Outgoing>,
        drawn: &'a mut Drawn,
        outputs: &'a mut Vec<crate::host::Output>,
    ) -> Env<'a> {
        Env { kernel, backings, region, host, outgoing, drawn, outputs }
    }

    /// ゲストの代わりに画素 `pixels` 個を写したことを、次に命令の数と一緒にホストへ知らせる。
    ///
    /// # 契約
    /// - 後: 次の [`crate::host::Clock::ran`] の仕事に `pixels` を足す @test(drawn_pixels_are_reported_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (数えるだけ)
    #[flux_rs::spec(fn(&mut Self, u64))]
    pub(crate) const fn drew(&mut self, pixels: u64) {
        self.drawn.add(pixels);
    }

    /// `process` のメモリへアクセスする。経路そのものの障害は実行を止める。
    ///
    /// ゲストのメモリを触るのは [`abi`] だけで、ここは env の外から呼べない (処理の関数は abi の関数を使う)。
    ///
    /// ```compile_fail,E0624
    /// fn peek(env: &mut sake::win::Env<'_>, process: kome::ProcessId) {
    ///     let _ = env.mem(process, |_| ());
    /// }
    /// ```
    ///
    /// # 契約
    /// - 拒む: メモリの経路そのものが壊れれば `Broken`@test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 後: `access` をそのプロセスのメモリで行った結果。見張りのページに触れていれば、そのページの見張りを外した (Windows は関数がゲストのバッファで見張りに触れても外す。guest/guard.golden の api_out) @test(sake::headless the_default_host_matches_windows) @test(sake::guests guard::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — `access` が書いた後で経路の障害が分かる @test(a_host_failure_and_a_hang_return_every_host_file)
    fn mem<R>(&mut self, process: ProcessId, mut access: impl FnMut(&mut Memory<'_>) -> R) -> Result<R, End> {
        // 直せるページに当たるたびに一つのページを写すか置くので、やり直しは利用者の範囲のページの数で尽きる。
        for _ in 0..REPAIRS {
            let mut memory = Memory::new(self.kernel, process, self.backings, self.region);
            let result = access(&mut memory);
            let guarded = memory.guarded();
            let repair = memory.fault().and_then(Repair::of);
            if let Some(broken) = memory.broken() {
                return Err(End::Broken(Broken::Memory(broken)));
            }
            if repair.is_some() && !memory.roll_back() {
                return Err(End::Broken(Broken::State("ページを直す前に書いた内容を戻せない")));
            }
            if let Some(addr) = guarded {
                self.unguard(process, addr)?;
            }
            match repair {
                // 書いた所を戻したので、直したページへ同じアクセスをはじめからやり直す。
                Some(repair) => self.repair(process, repair)?,
                None => return Ok(result),
            }
        }
        Err(End::Broken(Broken::State("ページを直しても同じアクセスが止まり続ける")))
    }

    /// 失敗したアクセスのページを直す。
    ///
    /// # 契約
    /// - 拒む: ページを写せないか置けなければ `End`
    /// - 後: 書き込み時の複製のページは写し ([`Env::privatize`])、関数の入口のページは置いた @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests apistub::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 実体を作った後で写すか置く途中で止まる
    pub(crate) fn repair(&mut self, process: ProcessId, repair: Repair) -> Result<(), End> {
        match repair {
            Repair::Copy(addr) => self.privatize(process, addr),
            Repair::Gate(addr) => crate::win::kernel32::vm::place_gate(self, process, addr),
        }
    }

    /// `addr` を含む書き込み時の複製のページを、このプロセスだけの新しい実体へ写して書ける権限にする
    /// (FILE_MAP_COPY の見え方へ初めて書いた。guest/filemap.golden の view.copy.query_written)。
    ///
    /// # 契約
    /// - 拒む: そのページが書き込み時の複製でないか、実体を作れない・置けない・kome が差し替えを拒めば `End`
    /// - 後: そのページだけが新しい実体を、元の内容のまま書ける権限で見せる (隣のページは共有のまま。guest/filemap.golden の view.copy.query_second) @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel, self.region
    /// - 失敗: 変えうる self.backings, self.kernel, self.region — 実体を作った後で差し替える途中で止まる (実体は参照を放して kome が回収する)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, ProcessId, kome::GuestAddr) -> Result<(), End>)]
    fn privatize(&mut self, process: ProcessId, addr: kome::GuestAddr) -> Result<(), End> {
        let page = addr.get() & !u64::from(sake_guestmem::PAGE - 1);
        let range = kome::GuestRange::new(kome::GuestAddr::new(page), u64::from(sake_guestmem::PAGE)).ok_or(End::Broken(Broken::State("写すページの範囲")))?;
        let backing = or_limit(self.kernel.create_backing(process, u64::from(sake_guestmem::PAGE)))?.map_err(End::Limit)?;
        if self.backings.insert(self.region, backing, u64::from(sake_guestmem::PAGE)).is_err() {
            self.kernel.release_backing(process, backing)?;
            return Err(End::Limit(Resource::HostMemory));
        }
        let privatized = self.backings.privatize(self.kernel, self.region, process, range, backing);
        // 以後はマッピングだけが実体を生かす (差し替えを拒まれたなら、放せば kome が回収する)。
        self.kernel.release_backing(process, backing)?;
        match privatized {
            Ok(_) => Ok(()),
            Err(kome::PrivatizeError::Kernel(error)) => Err(End::from(error)),
            Err(kome::PrivatizeError::Host(_)) => Err(End::Broken(Broken::State("写すページの内容が領域に無い"))),
        }
    }

    /// `addr` を含むページの見張りを外す (Windows の PAGE_GUARD は一度触れると外れる)。
    ///
    /// # 契約
    /// - 拒む: そのページにマッピングが無いか、kome が権限の変更を断れば `End`
    /// - 後: そのページだけの権限を、見張りを外した同じ権限にした (隣のページの見張りは残る。guest/guard.golden の query.page1_after_read) @test(sake::guests guard::the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, ProcessId, kome::GuestAddr) -> Result<(), End>)]
    pub(crate) fn unguard(&mut self, process: ProcessId, addr: kome::GuestAddr) -> Result<(), End> {
        let page = addr.get() & !u64::from(sake_guestmem::PAGE - 1);
        let mapping = self.kernel.mapping_at(process, kome::GuestAddr::new(page))?.ok_or(End::Broken(Broken::State("見張りのページにマッピングが無い")))?;
        let range = kome::GuestRange::new(kome::GuestAddr::new(page), u64::from(sake_guestmem::PAGE)).ok_or(End::Broken(Broken::State("見張りのページの範囲")))?;
        self.protect(process, range, mapping.prot().unguarded())?;
        Ok(())
    }

    /// 空いている範囲へ、0 で埋めた内容を持つマッピングを置く。
    ///
    /// # 契約
    /// - 拒む: 長さ 0 なら内部の不変条件の違反。kome の失敗なら `End` @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 後: 空いている範囲へ 0 で埋めた実体を置く。実体かマッピングを作れなければその資源。内容を置けなければ、台帳に置けなかった実体として残して参照を放し `HostMemory` (kome の回収で台帳から消える) @test(sake::headless the_default_host_matches_windows) @test(sake::vmfail vmfail::a_refused_allocation_reaches_the_guest)
    /// - 変える: self.backings, self.kernel, self.region
    /// - 失敗: 変えうる self.backings, self.kernel, self.region — 実体を作った後で置く途中で止まる @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 順序: 実体を作って覚え、置いてから実体の参照を放す (以後はマッピングだけが生かす) @test(cancelling_anywhere_returns_every_host_file)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &crate::win::kernel32::vm::Recording, ProcessId, Va, u32, Prot) -> Result<Result<(), Resource>, End>)]
    pub(crate) fn commit(&mut self, _recording: &crate::win::kernel32::vm::Recording, process: ProcessId, base: Va, len: u32, prot: Prot) -> Result<Result<(), Resource>, End> {
        let range = base.range(u64::from(len)).ok_or(End::Broken(Broken::State("長さ 0 の確保")))?;
        let backing = match or_limit(self.kernel.create_backing(process, u64::from(len)))? {
            Ok(backing) => backing,
            Err(resource) => return Ok(Err(resource)),
        };
        if self.backings.insert(self.region, backing, u64::from(len)).is_err() {
            self.kernel.release_backing(process, backing)?;
            return Ok(Err(Resource::HostMemory));
        }
        let source = MapSource::Backing { backing, offset: BackingOffset::new(0) };
        let mapped = or_limit(self.backings.map(self.kernel, process, range, source, prot))?;
        // 以後はマッピングだけが実体を生かす。外したときに kome が解放を知らせる。
        self.kernel.release_backing(process, backing)?;
        Ok(mapped.map(|_| ()))
    }

    /// 写像 (CreateFileMappingA) の内容の、0 で埋めた `len` バイトの実体を作って置く。実体の参照は `process` が持ち続ける
    /// (写像を使わなくなったときに放す)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 0 で埋めた実体を作って置き、その実体を返す。作れなければその資源。置けなければ参照を放して `HostMemory` (kome の回収で台帳から消える) @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel, self.region
    /// - 失敗: 変えうる self.backings, self.kernel, self.region — 実体を作った後で置く途中で止まる
    ///
    /// 篩型で絞らない: 大きさはどの値でも (kome が拒む)
    #[flux_rs::spec(fn(&mut Self, ProcessId, u64) -> Result<Result<BackingId, Resource>, End>)]
    pub(crate) fn create_shared(&mut self, process: ProcessId, len: u64) -> Result<Result<BackingId, Resource>, End> {
        let backing = match or_limit(self.kernel.create_backing(process, len))? {
            Ok(backing) => backing,
            Err(resource) => return Ok(Err(resource)),
        };
        if self.backings.insert(self.region, backing, len).is_err() {
            self.kernel.release_backing(process, backing)?;
            return Ok(Err(Resource::HostMemory));
        }
        Ok(Ok(backing))
    }

    /// 空いている範囲を、内容の無い予約にする。
    ///
    /// # 契約
    /// - 拒む: 長さ 0 なら内部の不変条件の違反。kome の失敗なら `End` @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 後: 空いている範囲を内容の無い予約にする。できなければその資源 @test(sake::headless the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel
    /// - 失敗: 変えうる self.backings, self.kernel — 予約の途中で止まる @test(a_host_failure_and_a_hang_return_every_host_file)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &crate::win::kernel32::vm::Recording, ProcessId, Va, u64) -> Result<Result<(), Resource>, End>)]
    pub(crate) fn reserve(&mut self, _recording: &crate::win::kernel32::vm::Recording, process: ProcessId, base: Va, len: u64) -> Result<Result<(), Resource>, End> {
        let range = base.range(len).ok_or(End::Broken(Broken::State("長さ 0 の予約")))?;
        Ok(or_limit(self.backings.map(self.kernel, process, range, MapSource::Reserved, Prot::NONE))?.map(|_| ()))
    }
    /// `process` の `range` へ `source` を置く (速い経路の表へも知らせる)。
    ///
    /// # 契約
    /// - 拒む: kome の `map` が拒めばそれ (何も変えない) @test(sake::guests image::the_default_host_matches_windows)
    /// - 後: kome の `map` の後と同じで、速い経路の表へ知らせた @test(sake::guests image::the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel
    /// - 失敗: 何も変えない @test(sake::memory memory::accesses_are_whole_or_change_nothing)
    pub(crate) fn map(&mut self, _recording: &crate::win::kernel32::vm::Recording, process: ProcessId, range: GuestRange, source: MapSource, prot: Prot) -> Result<MapGen, kome::Error> {
        self.backings.map(self.kernel, process, range, source, prot)
    }

    /// `process` の `range` のマッピングを外す (速い経路の表へも知らせる)。
    ///
    /// # 契約
    /// - 拒む: kome の `unmap` が拒めばそれ (何も変えない) @test(sake::headless the_default_host_matches_windows)
    /// - 後: kome の `unmap` の後と同じで、外したバイト数を返す @test(sake::headless the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel
    /// - 失敗: 何も変えない @test(sake::memory memory::accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &crate::win::kernel32::vm::Recording, ProcessId, GuestRange) -> Result<u64, kome::Error>)]
    pub(crate) fn unmap(&mut self, _recording: &crate::win::kernel32::vm::Recording, process: ProcessId, range: GuestRange) -> Result<u64, kome::Error> {
        self.backings.unmap(self.kernel, process, range)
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
    /// - 変える: self.backings
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&mut Self, ProcessId, BackingId, u32, Vec<u64>))]
    pub fn defer_copies(&mut self, process: ProcessId, backing: BackingId, base: u32, unwritten: Vec<u64>) {
        self.backings.defer_copies(process, backing, base, unwritten);
    }

    /// `process` の `range` の権限を `prot` にする (速い経路の表へも知らせる)。
    ///
    /// # 契約
    /// - 拒む: kome の `protect` が拒めばそれ (何も変えない) @test(sake::headless the_default_host_matches_windows)
    /// - 後: kome の `protect` の後と同じで、速い経路の表へ知らせた @test(sake::headless the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel
    /// - 失敗: 何も変えない @test(sake::memory memory::accesses_are_whole_or_change_nothing)
    pub fn protect(&mut self, process: ProcessId, range: GuestRange, prot: Prot) -> Result<MapGen, kome::Error> {
        self.backings.protect(self.kernel, process, range, prot)
    }

    /// kome が作った実体 `backing` (`len` バイト) を領域に置き、`contents` で埋める。
    ///
    /// # 契約
    /// - 拒む: 置けなければ `OutOfHostMemory` (何も変えない)。置いた後で埋められなければ偽
    /// - 後: 実体を領域に置き、先頭から `contents` を写す @test(sake::guests image::the_default_host_matches_windows)
    /// - 変える: self.backings, self.region
    /// - 失敗: 変えうる self.backings, self.region — 置いた後で埋められない @test(sake::dll dll::any_damaged_library_keeps_the_runtime_whole)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, BackingId, u64, &[u8]) -> Result<bool, OutOfHostMemory>)]
    pub fn fill(&mut self, backing: BackingId, len: u64, contents: &[u8]) -> Result<bool, OutOfHostMemory> {
        self.backings.insert(self.region, backing, len)?;
        Ok(self.backings.fill(self.region, backing, contents))
    }

    /// 写像の実体 `backing` の `offset` から `data` を書く。実体の外へ出るなら偽。
    ///
    /// # 契約
    /// - 後: 実体の中なら `data` を書いて頁の書き込みを数え真、外へ出れば何もせず偽 @test(sake::guests filemapro::the_default_host_matches_windows)
    /// - 変える: self.backings, self.region
    ///
    /// 篩型で絞らない: 位置と切れ端はどの値でも (実体の外は偽)
    #[flux_rs::spec(fn(&mut Self, BackingId, u64, &[u8]) -> bool)]
    pub(crate) fn write_shared(&mut self, backing: BackingId, offset: u64, data: &[u8]) -> bool {
        self.backings.write(self.region, backing, offset, data)
    }

    /// まだホストへ出していない要求 `io` の中身を覚える (実行統括が kome の発行の後にホストへ出す)。
    ///
    /// # 契約
    /// - 後: `io` の中身を覚える @test(sake::headless the_default_host_matches_windows)
    /// - 変える: self.outgoing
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
