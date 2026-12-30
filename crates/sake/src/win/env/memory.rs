//! ゲストのメモリを、機械を通して変える。

use super::*;

impl Env<'_> {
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
    /// - 失敗: 変えうる self — `access` が書いた後で経路の障害が分かる @test(a_host_failure_and_a_hang_return_every_host_file)
    pub(super) fn mem<R>(&mut self, process: ProcessId, mut access: impl FnMut(&mut Memory<'_>) -> R) -> Result<R, End> {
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
    /// - 失敗: 変えうる self.backings, self.kernel, self.region — 実体を作った後で差し替える途中で止まる (実体は参照を放して kome が回収する)
    #[flux_rs::spec(fn(&mut Self, ProcessId, kome::GuestAddr) -> Result<(), End>)]
    fn privatize(&mut self, process: ProcessId, addr: kome::GuestAddr) -> Result<(), End> {
        let page = page_of(addr.get());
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
    #[flux_rs::spec(fn(&mut Self, ProcessId, kome::GuestAddr) -> Result<(), End>)]
    pub(crate) fn unguard(&mut self, process: ProcessId, addr: kome::GuestAddr) -> Result<(), End> {
        let page = page_of(addr.get());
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
    /// - 失敗: 変えうる self.backings, self.kernel, self.region — 実体を作った後で置く途中で止まる @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 順序: 実体を作って覚え、置いてから実体の参照を放す (以後はマッピングだけが生かす) @test(cancelling_anywhere_returns_every_host_file)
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
    #[flux_rs::spec(fn(&mut Self, ProcessId, u64) -> Result<Result<BackingId, Resource>, End>)]
    pub fn create_shared(&mut self, process: ProcessId, len: u64) -> Result<Result<BackingId, Resource>, End> {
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
    /// - 失敗: 変えうる self.backings, self.kernel — 予約の途中で止まる @test(a_host_failure_and_a_hang_return_every_host_file)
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
    /// - 失敗: 何も変えない @test(sake::memory memory::accesses_are_whole_or_change_nothing)
    pub(crate) fn map(&mut self, _recording: &crate::win::kernel32::vm::Recording, process: ProcessId, range: GuestRange, source: MapSource, prot: Prot) -> Result<MapGen, kome::Error> {
        self.backings.map(self.kernel, process, range, source, prot)
    }

    /// `process` の `range` のマッピングを外す (速い経路の表へも知らせる)。
    ///
    /// # 契約
    /// - 拒む: kome の `unmap` が拒めばそれ (何も変えない) @test(sake::headless the_default_host_matches_windows)
    /// - 後: kome の `unmap` の後と同じで、外したバイト数を返す @test(sake::headless the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::memory memory::accesses_are_whole_or_change_nothing)
    #[flux_rs::spec(fn(&mut Self, &crate::win::kernel32::vm::Recording, ProcessId, GuestRange) -> Result<u64, kome::Error>)]
    pub(crate) fn unmap(&mut self, _recording: &crate::win::kernel32::vm::Recording, process: ProcessId, range: GuestRange) -> Result<u64, kome::Error> {
        self.backings.unmap(self.kernel, process, range)
    }
}
