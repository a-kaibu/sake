//! 一つのプロセスの速い経路の表と、その変更の番号。
//!
//! 表 (kome の `SoftTlb`) を書き換える操作は全てここを通り、そのたびに変更の番号を進める
//! (欄は外から触れない)。実行器が表の写しを持つとき (wasmi の `env.guest`)、番号が同じなら写し直さない。

use kome::{Access, BackingPage, CodePages, GuestAddr, Kernel, LinearLayout, MapChange, MapGen, NotFast, ProcessId, SoftTlb, SpaceObserver, Synced, TlbEntry, Translator};

/// 一つのプロセスの速い経路の表。
pub(super) struct Table {
    tlb: SoftTlb<u32>,
    /// 変更の番号: 書き換えられる形で貸すたびに一つ進む。
    epoch: u64,
}

impl Table {
    /// 表 `tlb` を、変更の番号 0 で持つ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `tlb` を持ち、変更の番号が 0 の表 @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    pub(super) const fn new(tlb: SoftTlb<u32>) -> Table {
        Table { tlb, epoch: 0 }
    }

    /// 変更の番号を一つ進める (一周しない: u64)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 変更の番号が前と違う @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: self.epoch
    fn touch(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }

    /// 表を `kernel` の今のアドレス空間とコードの頁 `code` に合わせる ([`SoftTlb::sync`])。項目を変えたときだけ
    /// 変更の番号を進める (実行を始めるたびに呼ぶので、変わらない表を毎回写し直さない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: SoftTlb::sync と同じ。`Synced::Unchanged` でなければ変更の番号を進める @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: self.epoch, self.tlb
    pub(super) fn sync(&mut self, kernel: &Kernel, code: &CodePages) {
        match self.tlb.sync(kernel, code) {
            Synced::Unchanged => {}
            Synced::WritesBarred | Synced::Flushed => self.touch(),
        }
    }

    /// `addr` の頁を載せる ([`SoftTlb::fill`])。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: SoftTlb::fill と同じ
    /// - 後: SoftTlb::fill と同じ。変更の番号を進める @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: self.epoch, self.tlb
    /// - 失敗: 変えうる self.epoch — 番号だけが進む (写しを持つ側は写し直すだけ)
    pub(super) fn fill(&mut self, kernel: &Kernel, layout: &LinearLayout, code: &CodePages, addr: GuestAddr, access: Access) -> Result<TlbEntry<u32>, NotFast> {
        self.touch();
        self.tlb.fill(kernel, layout, code, addr, access)
    }

    /// `addr` の頁を翻訳したコードの頁として守る ([`SoftTlb::protect_code`])。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: SoftTlb::protect_code と同じ
    /// - 後: SoftTlb::protect_code と同じ。変更の番号を進める @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: code, self.epoch, self.tlb
    /// - 失敗: 変えうる self.epoch — 番号だけが進む (写しを持つ側は写し直すだけ)
    pub(super) fn protect_code(&mut self, kernel: &Kernel, code: &mut CodePages, addr: GuestAddr, by: Translator<'_>) -> Result<BackingPage, NotFast> {
        self.touch();
        self.tlb.protect_code(kernel, code, addr, by)
    }

    /// `page` を写す項目の書き込みの側を空ける ([`SoftTlb::bar_writes`])。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: SoftTlb::bar_writes と同じ。変更の番号を進める @test(sake::translated translated::the_headless_scenario_translated_matches_windows)
    /// - 変える: self.epoch, self.tlb
    pub(super) fn bar_writes(&mut self, page: BackingPage) {
        self.touch();
        self.tlb.bar_writes(page);
    }
}

impl SpaceObserver for Table {
    fn changed(&mut self, process: ProcessId, generation: MapGen, change: MapChange) {
        self.touch();
        self.tlb.changed(process, generation, change);
    }

    fn cleared(&mut self, process: ProcessId) {
        self.touch();
        self.tlb.cleared(process);
    }
}

impl sake_wasm::dispatch::FastTable for Table {
    /// # 契約
    /// - 前: なし
    /// - 後: 表の項目の数 (32 ビットに収まらなければ 0)
    fn slots(&self) -> u32 {
        u32::try_from(self.tlb.entries().len()).unwrap_or(0)
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 表の項目の並びの、ホストのアドレス
    fn host_addr(&self) -> usize {
        self.tlb.entries().as_ptr().addr()
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 各項目の読み・書き・足す値の 3 語を小さい端で `out` へ並べ、`out` がちょうどその長さなら真
    /// - 変える: なし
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
    /// - 前: なし
    /// - 後: 変更の番号。表を書き換えられる形で貸すたびに変わる
    fn epoch(&self) -> u64 {
        self.epoch
    }
}
