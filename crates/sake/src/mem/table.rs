//! 一つのプロセスの速い経路の表と、その変更の番号。
//!
//! 変更の番号は kome の `SoftTlb::edits` (項目を変えた回数) をそのまま使う。実行器が表の写しを持つとき
//! (wasmi の `env.guest`)、番号が同じなら写し直さない。

use kome::{Access, BackingPage, CodePages, GuestAddr, Kernel, LinearLayout, MapChange, MapGen, NotFast, ProcessId, SoftTlb, SpaceObserver, Synced, TlbEntry, Translator};

/// 一つのプロセスの速い経路の表。
pub(super) struct Table {
    tlb: SoftTlb<u32>,
}

impl Table {
    /// 表 `tlb` を持つ。
    ///
    /// # 契約
    /// - 後: `tlb` を持つ表 @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(SoftTlb<u32>) -> Table)]
    pub(super) const fn new(tlb: SoftTlb<u32>) -> Table {
        Table { tlb }
    }

    /// 表を `kernel` の今のアドレス空間とコードの頁 `code` に合わせる ([`SoftTlb::sync`])。項目を変えたときだけ
    /// 変更の番号が進む (実行を始めるたびに呼ぶので、変わらない表を毎回写し直さない)。
    ///
    /// # 契約
    /// - 後: SoftTlb::sync と同じ @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: self.tlb
    pub(super) fn sync(&mut self, kernel: &Kernel, code: &CodePages) {
        // どう変えたかは要らない: 変えていれば SoftTlb::edits が進み、写しを持つ実行器はそれを見る。
        match self.tlb.sync(kernel, code) {
            Synced::Unchanged | Synced::WritesBarred | Synced::Flushed => {}
        }
    }

    /// 翻訳したコードと同じ照合 ([`SoftTlb::probe`]): 当たれば `addr` のバイトの線形領域の中の位置。
    ///
    /// # 契約
    /// - 拒む: 実行のためのアクセスか、`addr` の頁の項目の `access` の側が当たらなければ `None`
    /// - 後: SoftTlb::probe と同じ (基準の経路が `addr` に届ける実体の位置の、線形領域の中の位置) @test(sake::memory memory::accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 位置は線形領域のどこでもありうる。
    #[flux_rs::sig(fn(&Self, addr: GuestAddr, access: Access) -> Option<u64>)]
    pub(super) fn lookup(&self, addr: GuestAddr, access: Access) -> Option<u64> {
        self.tlb.probe(addr, access).map(kome::LinearOffset::get)
    }

    /// `addr` の頁を載せる ([`SoftTlb::fill`])。
    ///
    /// # 契約
    /// - 拒む: SoftTlb::fill と同じ
    /// - 後: SoftTlb::fill と同じ。項目を変えれば変更の番号が進む @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: self.tlb
    /// - 失敗: 変えうる self.tlb — SoftTlb::fill と同じ (合っていなかった表は拒む前に空にしている)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, &Kernel, &LinearLayout, &CodePages, GuestAddr, Access) -> Result<TlbEntry<u32>, NotFast>)]
    pub(super) fn fill(&mut self, kernel: &Kernel, layout: &LinearLayout, code: &CodePages, addr: GuestAddr, access: Access) -> Result<TlbEntry<u32>, NotFast> {
        self.tlb.fill(kernel, layout, code, addr, access)
    }

    /// `addr` の頁を翻訳したコードの頁として守る ([`SoftTlb::protect_code`])。
    ///
    /// # 契約
    /// - 拒む: SoftTlb::protect_code と同じ
    /// - 後: SoftTlb::protect_code と同じ。項目を変えれば変更の番号が進む @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: code, self.tlb
    /// - 失敗: 何も変えない
    pub(super) fn protect_code(&mut self, kernel: &Kernel, code: &mut CodePages, addr: GuestAddr, by: Translator<'_>) -> Result<BackingPage, NotFast> {
        self.tlb.protect_code(kernel, code, addr, by)
    }

    /// `page` を写す項目の書き込みの側を空ける ([`SoftTlb::bar_writes`])。
    ///
    /// # 契約
    /// - 後: SoftTlb::bar_writes と同じ。項目を変えれば変更の番号が進む @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: self.tlb
    pub(super) fn bar_writes(&mut self, page: BackingPage) {
        self.tlb.bar_writes(page);
    }
}

impl SpaceObserver for Table {
    fn changed(&mut self, process: ProcessId, generation: MapGen, change: MapChange) {
        self.tlb.changed(process, generation, change);
    }

    fn cleared(&mut self, process: ProcessId) {
        self.tlb.cleared(process);
    }
}

impl sake_guestmem::backing::FastTable for Table {
    /// # 契約
    /// - 後: 表の項目の数 ([`sake_guestmem::tlb::TLB_SLOTS`] を超えるなら 0。速い経路はその数より多い項目を読まない)
    #[flux_rs::sig(fn(&Self) -> u32{v: v <= 1024})]
    fn slots(&self) -> u32 {
        let count = u32::try_from(self.tlb.entries().len()).unwrap_or(0);
        if count <= sake_guestmem::tlb::TLB_SLOTS { count } else { 0 }
    }

    /// # 契約
    /// - 後: 表の項目の並びの、ホストのアドレス
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    fn host_addr(&self) -> usize {
        self.tlb.entries().as_ptr().addr()
    }

    /// # 契約
    /// - 後: 各項目の読み・書き・足す値の 3 語を小さい端で `out` へ並べ、`out` がちょうどその長さなら真
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &mut [u8]) -> bool)]
    fn copy_to(&self, out: &mut [u8]) -> bool {
        let entries = self.tlb.entries();
        let (chunks, rest) = out.as_chunks_mut::<12>();
        if chunks.len() != entries.len() || !rest.is_empty() {
            return false;
        }
        for (chunk, entry) in chunks.iter_mut().zip(entries) {
            let (read, more) = chunk.split_at_mut(4);
            let (write, addend) = more.split_at_mut(4);
            read.copy_from_slice(&entry.read().to_le_bytes());
            write.copy_from_slice(&entry.write().to_le_bytes());
            addend.copy_from_slice(&entry.addend().to_le_bytes());
        }
        true
    }

    /// # 契約
    /// - 後: 変更の番号: 表の項目を変えた回数 (SoftTlb::edits)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn epoch(&self) -> u64 {
        self.tlb.edits()
    }
}
