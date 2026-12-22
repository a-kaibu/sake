//! 全てのプロセスの速い経路の表 ([`Tlbs`])。

use std::collections::BTreeMap;

use kome::{BackingPage, CodePages, Kernel, MapChange, MapGen, ProcessId, SoftTlb, SpaceObserver};

use super::PAGE;
use super::table::{Table, Word};

/// 全てのプロセスの速い経路の表。対応の変更は、変わったプロセスの表だけが受け取る。
#[derive(Default)]
pub(super) struct Tlbs {
    /// 32 ビットの番地で引く表。
    pub(super) narrow: BTreeMap<ProcessId, Table<u32>>,
    /// 64 ビットの番地で引く表。
    pub(super) wide: BTreeMap<ProcessId, Table<u64>>,
}

impl Tlbs {
    /// 表を、`kernel` の今のアドレス空間とコードの頁 `code` に合わせる。
    ///
    /// # 契約
    /// - 後: `process` の、ある表の全てを合わせた ([`Table::sync`]) @test(a_change_the_table_was_not_told_about_is_dropped_before_the_next_access)
    /// - 変える: self
    pub(super) fn sync(&mut self, kernel: &Kernel, process: ProcessId, code: &CodePages) {
        if let Some(table) = self.narrow.get_mut(&process) {
            table.sync(kernel, code);
        }
        if let Some(table) = self.wide.get_mut(&process) {
            table.sync(kernel, code);
        }
    }

    /// `process` の表を捨てる。
    ///
    /// # 契約
    /// - 後: `process` の表は無い
    /// - 変える: self
    pub(super) fn remove(&mut self, process: ProcessId) {
        self.narrow.remove(&process);
        self.wide.remove(&process);
    }

    /// `process` の他の全ての表で、実体の頁 `page` の書き込みの側を空ける。
    ///
    /// # 契約
    /// - 後: 他のプロセスの表は、`page` を写す項目の書き込みの側が空 ([`Table::bar_writes`]) @test(sake::codeset codeset::a_page_already_holding_code_is_protected_again_without_touching_the_table)
    /// - 変える: self
    pub(super) fn bar_others(&mut self, process: ProcessId, page: BackingPage) {
        for (_, table) in self.narrow.iter_mut().filter(|(other, _)| **other != process) {
            table.bar_writes(page);
        }
        for (_, table) in self.wide.iter_mut().filter(|(other, _)| **other != process) {
            table.bar_writes(page);
        }
    }

    /// `process` の表を、無ければ作って足す。作れなければ (ホストのメモリが足りない) 偽で、そのプロセスの
    /// ブロックのアクセスは全て遅い経路を通り、翻訳したコードは置かない ([`super::Memory::protect_code`])。
    ///
    /// # 契約
    /// - 後: 表があるか作って足せば真。無くて、ホストのメモリが足りずに作れなければ何も足さずに偽
    /// - 変える: self
    pub(super) fn make<W: Word>(&mut self, process: ProcessId) -> bool {
        if W::table(self, process).is_some() {
            return true;
        }
        let Some(table) = usize::try_from(sake_guestmem::tlb::TLB_SLOTS).ok().and_then(|slots| SoftTlb::new(process, PAGE, slots).ok()) else { return false };
        W::insert(self, process, Table::new(table));
        true
    }
}

impl SpaceObserver for Tlbs {
    fn changed(&mut self, process: ProcessId, generation: MapGen, change: MapChange) {
        if let Some(table) = self.narrow.get_mut(&process) {
            table.changed(process, generation, change);
        }
        if let Some(table) = self.wide.get_mut(&process) {
            table.changed(process, generation, change);
        }
    }

    fn cleared(&mut self, process: ProcessId) {
        if let Some(table) = self.narrow.get_mut(&process) {
            table.cleared(process);
        }
        if let Some(table) = self.wide.get_mut(&process) {
            table.cleared(process);
        }
    }
}
