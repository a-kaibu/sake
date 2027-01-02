//! 名前で作るセレクタ。実行ファイルに無い名前は、ヒープに書いた名前をセレクタにする。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::input::Input;

use sake_mac_core::objc::library::Named;

use super::Messaging;
use crate::calls::{Service, Stop};

/// 決まったセレクタの番地の在り処。
#[derive(Clone, Copy, Debug)]
pub(super) enum Place {
    /// 実行ファイルが使うセレクタの欄。同じ名前は同じ番地にする。
    Slot(u64),
    /// libobjc のデータの中の名前。
    Literal(u64),
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 決まったセレクタの番地。
    pub(super) fn selector(&mut self, messaging: &Messaging, named: Named) -> Result<u64, Stop> {
        match messaging.selectors.get(named.name()) {
            Some(Place::Slot(slot)) => self.pointer(*slot),
            Some(Place::Literal(at)) => Ok(*at),
            None => Err(Stop::End(crate::end::state("決まったセレクタが表に無い"))),
        }
    }

    /// 名前が `name` のセレクタの番地。実行ファイルに欄があればその値、無ければヒープに書いた名前 (同じ名前は同じ番地)。
    pub(super) fn selector_named(&mut self, messaging: &mut Messaging, name: &[u8]) -> Result<u64, Stop> {
        if let Some(slot) = messaging.used.get(name) {
            return self.pointer(*slot);
        }
        // (ランタイム自身が送るセレクタは、libobjc のデータの名前がそのセレクタ)
        if let Some(Place::Literal(at)) = messaging.selectors.get(name) {
            return Ok(*at);
        }
        if let Some(at) = messaging.written.get(name) {
            return Ok(*at);
        }
        let at = self.allocate(sake_num::len64(name.len()).saturating_add(1))?;
        if at == 0 {
            return Err(Stop::Errno(crate::calls::NO_MEMORY));
        }
        self.give(at, &[name, &[0]].concat())?;
        messaging.written.insert(name.to_vec(), at);
        Ok(at)
    }
}
