//! 書庫を開いて見出しと前後の書庫の名前を読み、知らせるまで。

use super::{Act, Buffers, Call, END, Fault, Job, Load, NEXT, NEXT_DISK, NOTE, PREVIOUS, Phase, Reply, SCRATCH, Store, long, text, word};
use crate::header::{HEADER, Probe, probe};

/// 書庫を開くときの旗 (_O_BINARY)。
pub const OPEN_FLAGS: u32 = 0x8000;
/// 書庫を開くときの保護 (_S_IREAD | _S_IWRITE)。
pub const OPEN_MODE: u32 = 0x180;
/// 名前を読む長さ。
pub(super) const NAME_ROOM: u32 = 0x100;
/// 前の書庫がある旗。
const PREVIOUS_FLAG: u16 = 1;
/// 次の書庫がある旗。
const NEXT_FLAG: u16 = 2;

impl Job {
    /// 置き場を消して、初めの書庫を開く。
    pub(super) fn start(&mut self) -> Act {
        let mut bytes = self.order.open.clone();
        bytes.push(0);
        let stores = vec![Store { at: self.at(NOTE), bytes: vec![0; (END - NOTE) as usize] }, Store { at: self.at(SCRATCH), bytes }];
        self.call(Phase::Opened, stores, Call::Open, Vec::new())
    }

    /// 初めの書庫を開いた。
    pub(super) fn opened(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::NotFound);
        }
        self.open.push(reply.value);
        self.call(Phase::Reopened, Vec::new(), Call::Open, Vec::new())
    }

    /// 二つ目の書庫を開いた。
    pub(super) fn reopened(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::NotFound);
        }
        self.open.push(reply.value);
        let (file, at) = (self.tables(), self.at(SCRATCH));
        self.read(Phase::Header, file, at, HEADER as u32)
    }

    /// 見出しを読んだ。
    pub(super) fn header(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        let bytes = reply.read();
        let found = match probe(bytes) {
            Probe::Foreign => return self.fail(Fault::NotCabinet),
            Probe::Version(version) => return self.fail_with(Fault::Version, u32::from(version)),
            Probe::Found(found) => found,
        };
        let Some([t0, t1, t2, t3]) = bytes.get(16..20).and_then(|field| <[u8; 4]>::try_from(field).ok()) else {
            return self.fail(Fault::NotCabinet);
        };
        self.cabinet.table = u32::from_le_bytes([t0, t1, t2, t3]);
        self.cabinet.folders = found.folders;
        self.cabinet.files = found.files;
        self.cabinet.flags = found.flags;
        self.cabinet.set = found.set;
        self.cabinet.index = found.index;
        self.files = found.files;
        self.reserved(buffers)
    }

    /// 見出し・予備の場所が揃った。今の位置を尋ねてから、名前を読む。
    pub(super) fn named(&mut self) -> Act {
        let flags = self.cabinet.flags;
        self.names = if flags & PREVIOUS_FLAG != 0 { 2 } else { 0 } | if flags & NEXT_FLAG != 0 { 4 } else { 0 };
        self.tell(Phase::Told)
    }

    /// 表を読む側の今の位置を尋ねる。
    pub(super) fn tell(&mut self, next: Phase) -> Act {
        let file = self.tables();
        self.seek(next, file, 0, 1)
    }

    /// 今の位置が分かった。名前が残っていれば読み、無ければファイルの表へ動く。
    pub(super) fn told(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        self.position = reply.value;
        let file = self.tables();
        if self.names == 0 {
            self.cabinet.folder_table = reply.value;
            let table = self.cabinet.table;
            return self.seek(Phase::TableSought, file, table, 0);
        }
        let at = self.at(SCRATCH);
        self.read(Phase::NameRead, file, at, NAME_ROOM)
    }

    /// 前後の書庫の名前を一つ読んだ。残りの旗の下の桁から、前の書庫、前のディスク、次の書庫、次のディスクの順。
    pub(super) fn name_read(&mut self, reply: Reply<'_>) -> Act {
        let Some(name) = text(reply.read()) else {
            return self.fail(Fault::Corrupt);
        };
        let Some(after) = u32::try_from(name.len()).ok().and_then(|len| len.checked_add(1)).and_then(|len| self.position.checked_add(len)) else {
            return self.fail(Fault::Corrupt);
        };
        // `names` は前の二つ (2) と次の二つ (4) の和。前の名前が残っていれば 2 か 6、次だけなら 4。
        let slot = match self.names {
            6 | 2 => Some(PREVIOUS),
            5 | 1 => None,
            4 => Some(NEXT),
            _ => Some(NEXT_DISK),
        };
        let mut stores = Vec::new();
        if let Some(slot) = slot {
            let mut bytes = name.to_vec();
            bytes.push(0);
            stores.push(Store { at: self.at(slot), bytes });
        }
        self.names = match self.names {
            6 => 5,
            5 => 4,
            4 => 3,
            2 => 1,
            3 => 0,
            _ => 0,
        };
        let file = self.tables();
        self.call(Phase::NameSkipped, stores, Call::Seek { file, offset: after, origin: 0 }, Vec::new())
    }

    /// ファイルの表の位置へ動いた。書庫を知らせる。
    pub(super) fn table_sought(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let mut stores = self.named_fields();
        stores.push(long(self.at(NOTE + 12), self.order.path));
        stores.extend(self.fields());
        self.call(Phase::Informed, stores, Call::Notify { kind: 0 }, Vec::new())
    }

    /// psz1 と psz2 に次の書庫とディスクの名前。
    pub(super) fn named_fields(&self) -> Vec<Store> {
        vec![long(self.at(NOTE + 4), self.at(NEXT)), long(self.at(NOTE + 8), self.at(NEXT_DISK))]
    }

    /// pv と組の番号と書庫の番号。
    fn fields(&self) -> Vec<Store> {
        vec![long(self.at(NOTE + 16), self.order.user), word(self.at(NOTE + 30), self.cabinet.set), word(self.at(NOTE + 32), self.cabinet.index)]
    }

    /// 書庫を知らせた。
    pub(super) fn informed(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        if self.order.decrypt {
            return self.unlock_cabinet(buffers);
        }
        self.tell(Phase::ListTold)
    }

    /// 復号の関数が書庫の予備の場所を受けた。
    pub(super) fn unlocked(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        self.tell(Phase::ListTold)
    }

    /// 復号の知らせ (fdidtNEW_CABINET)。
    fn unlock_cabinet(&mut self, buffers: &Buffers) -> Act {
        let stores = vec![
            long(self.at(super::DECRYPT), 0),
            long(self.at(super::DECRYPT + 4), self.order.user),
            long(self.at(super::DECRYPT + 8), buffers.header_at),
            word(self.at(super::DECRYPT + 12), self.cabinet.header_reserve),
            word(self.at(super::DECRYPT + 14), self.cabinet.set),
            word(self.at(super::DECRYPT + 16), self.cabinet.index),
        ];
        self.call(Phase::Unlocked, stores, Call::Decrypt, Vec::<Load>::new())
    }
}
