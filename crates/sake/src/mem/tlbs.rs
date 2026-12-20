//! 全てのプロセスの速い経路の表 ([`Tlbs`])。

use std::collections::BTreeMap;

use kome::{MapChange, MapGen, ProcessId, SoftTlb, SpaceObserver};

use super::PAGE;
use super::table::Table;

/// 全てのプロセスの速い経路の表。対応の変更は、変わったプロセスの表だけが受け取る。
pub(super) struct Tlbs(pub(super) BTreeMap<ProcessId, Table>);


impl Tlbs {
    /// `process` の表を、無ければ作って足す。作れなければ (ホストのメモリが足りない) 偽で、そのプロセスの
    /// ブロックのアクセスは全て遅い経路を通り、翻訳したコードは置かない ([`super::Memory::protect_code`])。
    ///
    /// # 契約
    /// - 後: 表があるか作って足せば真。無くて、ホストのメモリが足りずに作れなければ何も足さずに偽
    /// - 変える: self
    pub(super) fn make(&mut self, process: ProcessId) -> bool {
        if self.0.contains_key(&process) {
            return true;
        }
        let Some(table) = usize::try_from(sake_guestmem::tlb::TLB_SLOTS).ok().and_then(|slots| SoftTlb::new(process, PAGE, slots).ok()) else { return false };
        self.0.insert(process, Table::new(table));
        true
    }

    /// `process` の表を貸す ([`Tlbs::make`] で作ってから)。
    ///
    /// # 契約
    /// - 拒む: 表が無ければ `None`
    /// - 後: `process` の表を書き換えられる形で返す (自らは変えない)
    /// - 変える: self
    pub(super) fn table(&mut self, process: ProcessId) -> Option<&mut Table> {
        self.0.get_mut(&process)
    }
}

impl SpaceObserver for Tlbs {
    fn changed(&mut self, process: ProcessId, generation: MapGen, change: MapChange) {
        if let Some(table) = self.0.get_mut(&process) {
            table.changed(process, generation, change);
        }
    }

    fn cleared(&mut self, process: ProcessId) {
        if let Some(table) = self.0.get_mut(&process) {
            table.cleared(process);
        }
    }
}
