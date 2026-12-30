//! 書庫を開いて見出しと前後の書庫の名前を読み、知らせるまで。

use super::spanning::PATH;
use super::{Act, Buffers, Call, Fault, Job, Load, NOTE, Decrypt, Note, Phase, Reply, SCRATCH, Store, long, name_and_next, word};
use crate::header::{HEADER, Probe, probe};

/// 書庫を開くときの旗 (_O_BINARY)。
pub const OPEN_FLAGS: u32 = 0x8000;
/// 書庫を開くときの保護 (_S_IREAD | _S_IWRITE)。
pub const OPEN_MODE: u32 = 0x180;
/// 名前を読む長さ。
pub(super) const NAME_ROOM: u32 = 0x100;
/// 見出しの固定の欄の長さ。
const HEADER_BYTES: u32 = 36;
const _: () = assert!(HEADER == 36);
/// 前の書庫がある旗。
const PREVIOUS_FLAG: u16 = 1;
/// 次の書庫がある旗。
const NEXT_FLAG: u16 = 2;

impl Job {
    /// 置き場を消して、初めの書庫を開く。
    pub(super) fn start(&mut self) -> Act {
        let mut bytes = self.order.open.clone();
        bytes.push(0);
        // 知らせの構造体から前の書庫のディスクの名前の置き場の前までを 0 にする。
        let cleared = vec![0; sake_num::host_len(self.places().previous_disk.wrapping_sub(NOTE))];
        let stores = vec![Store { at: self.at(NOTE), bytes: cleared }, Store { at: self.at(SCRATCH), bytes }];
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
        self.read(Phase::Header, file, at, HEADER_BYTES)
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
        if !self.follows() {
            return self.fail(Fault::WrongCabinet);
        }
        let act = self.reserved(buffers);
        if self.opening_next() { self.forget_names(act) } else { act }
    }

    /// 見出し・予備の場所が揃った。今の位置を尋ねてから、名前を読む。
    pub(super) fn named(&mut self) -> Act {
        let flags = self.cabinet.flags;
        self.names = if flags & PREVIOUS_FLAG == 0 { 0 } else { 0b0011 } | if flags & NEXT_FLAG == 0 { 0 } else { 0b1100 };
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
        let Some((name, after)) = name_and_next(reply.read(), self.position) else {
            return self.fail(Fault::Corrupt);
        };
        // `names` の下の桁から、前の書庫、前のディスク、次の書庫、次のディスクの順。前のディスクの名前は知らせに使わない。
        let held = self.places();
        let slot = [Some(held.previous), Some(held.previous_disk), Some(held.next), Some(held.next_disk)].into_iter().zip(0_u32..).find_map(|(slot, bit)| (self.names.trailing_zeros() == bit).then_some(slot)).flatten();
        let mut stores = Vec::new();
        if let Some(slot) = slot {
            let mut bytes = name.to_vec();
            bytes.push(0);
            stores.push(Store { at: self.at(slot), bytes });
        }
        self.names &= self.names.wrapping_sub(1);
        let file = self.tables();
        self.call(Phase::NameSkipped, stores, Call::Seek { file, offset: after, origin: 0 }, Vec::new())
    }

    /// ファイルの表の位置へ動いた。書庫を知らせる。
    pub(super) fn table_sought(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let mut stores = self.named_fields();
        if self.opening_next() {
            let mut path = self.path.clone();
            path.push(0);
            stores.push(Store { at: self.at(PATH), bytes: path });
            stores.push(self.address(self.note(Note::Third), u64::from(self.at(PATH))));
        } else {
            stores.push(self.address(self.note(Note::Third), u64::from(self.order.path)));
        }
        stores.extend(self.fields());
        self.call(Phase::Informed, stores, Call::Notify { kind: 0 }, Vec::new())
    }

    /// psz1 と psz2 に次の書庫とディスクの名前。
    pub(super) fn named_fields(&self) -> Vec<Store> {
        vec![self.address(self.note(Note::First), u64::from(self.at(self.places().next))), self.address(self.note(Note::Second), u64::from(self.at(self.places().next_disk)))]
    }

    /// pv と組の番号と書庫の番号。
    fn fields(&self) -> Vec<Store> {
        vec![self.address(self.note(Note::User), self.order.user), word(self.note(Note::Set), self.cabinet.set), word(self.note(Note::Cabinet), self.cabinet.index)]
    }

    /// 書庫を知らせた。
    pub(super) fn informed(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        if self.order.decrypt {
            return self.unlock_cabinet(buffers);
        }
        self.list()
    }

    /// 復号の関数が書庫の予備の場所を受けた。
    pub(super) fn unlocked(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        self.list()
    }

    /// 知らせた書庫を読み続ける。次の書庫ならファイルの数は知らせない。
    fn list(&mut self) -> Act {
        if self.opening_next() { self.next_folder() } else { self.tell(Phase::ListTold) }
    }

    /// 復号の知らせ (fdidtNEW_CABINET)。
    fn unlock_cabinet(&mut self, buffers: &Buffers) -> Act {
        let stores = vec![
            long(self.decrypt(Decrypt::Kind), 0),
            self.address(self.decrypt(Decrypt::User), self.order.user),
            self.address(self.decrypt(Decrypt::Reserve), u64::from(buffers.header_at)),
            word(self.decrypt(Decrypt::Length), self.cabinet.header_reserve),
            word(self.decrypt(Decrypt::Number), self.cabinet.set),
            word(self.decrypt(Decrypt::Cabinet), self.cabinet.index),
        ];
        self.call(Phase::Unlocked, stores, Call::Decrypt, Vec::<Load>::new())
    }
}
