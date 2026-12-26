//! ファイルの表を順に読み、写すかを尋ね、閉じることを知らせ、終わりを知らせる。

use super::opening::NAME_ROOM;
use super::{Act, Buffers, Call, Fault, Job, NAME, NOTE, PREVIOUS, Phase, Refusal, Reply, SCRATCH, Store, long, text, word};

/// まとまりの番号のうち、書庫をまたぐファイルを指す初めの値。
const CONTINUED: u16 = 0xfffd;
/// 属性の「閉じた後に実行する」の桁。
const RUN_AFTER: u16 = 0x40;
/// CFFILE の固定の欄の大きさ。
const ENTRY: u32 = 16;

impl Job {
    /// ファイルの数を知らせる (fdintENUMERATE)。
    pub(super) fn list_told(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let mut stores = self.named_fields();
        stores.push(long(self.at(NOTE), self.cabinet.table));
        stores.push(word(self.at(NOTE + 34), self.cabinet.files));
        self.call(Phase::Listed, stores, Call::Notify { kind: 5 }, Vec::new())
    }

    /// ファイルの数を知らせた。
    pub(super) fn listed(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        self.next_entry()
    }

    /// 次のファイル。残りが無ければ終わりを知らせる。
    fn next_entry(&mut self) -> Act {
        if self.files == 0 {
            return self.tell(Phase::EndTold);
        }
        self.files = self.files.saturating_sub(1);
        let (file, at) = (self.tables(), self.at(SCRATCH));
        self.read(Phase::EntryRead, file, at, ENTRY)
    }

    /// CFFILE の固定の欄を読んだ。
    pub(super) fn entry_read(&mut self, reply: Reply<'_>) -> Act {
        let Some([s0, s1, s2, s3, o0, o1, o2, o3, f0, f1, d0, d1, t0, t1, a0, a1]) = reply.array() else {
            return self.fail(Fault::Corrupt);
        };
        let size = u32::from_le_bytes([s0, s1, s2, s3]);
        self.entry.size = size;
        self.entry.left = size;
        self.entry.offset = u32::from_le_bytes([o0, o1, o2, o3]);
        self.entry.folder = u16::from_le_bytes([f0, f1]);
        self.entry.date = u16::from_le_bytes([d0, d1]);
        self.entry.time = u16::from_le_bytes([t0, t1]);
        self.entry.attribs = u16::from_le_bytes([a0, a1]);
        self.tell(Phase::EntryTold)
    }

    /// 名前の位置が分かった。名前を読む。
    pub(super) fn entry_told(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        self.position = reply.value;
        let (file, at) = (self.tables(), self.at(SCRATCH));
        self.read(Phase::EntryName, file, at, NAME_ROOM)
    }

    /// 名前を読んだ。次の欄の位置へ動く。
    pub(super) fn entry_name(&mut self, reply: Reply<'_>) -> Act {
        let Some(name) = text(reply.read()) else {
            return self.fail(Fault::Corrupt);
        };
        let Some(after) = u32::try_from(name.len()).ok().and_then(|len| len.checked_add(1)).and_then(|len| self.position.checked_add(len)) else {
            return self.fail(Fault::Corrupt);
        };
        let mut bytes = name.to_vec();
        bytes.push(0);
        let stores = vec![Store { at: self.at(NAME), bytes }];
        let file = self.tables();
        self.call(Phase::EntrySought, stores, Call::Seek { file, offset: after, origin: 0 }, Vec::new())
    }

    /// 次の欄の位置へ動いた。まとまりの番号が範囲の中なら写すかを尋ねる。
    pub(super) fn entry_sought(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        if self.entry.folder >= CONTINUED {
            return Act::Refused(Refusal::Spanned);
        }
        if self.entry.folder >= self.cabinet.folders {
            return self.next_entry();
        }
        let mut stores = self.file_fields(self.entry.attribs);
        stores.push(long(self.at(NOTE), self.entry.size));
        self.call(Phase::Asked, stores, Call::Notify { kind: 2 }, Vec::new())
    }

    /// ファイルの知らせに共通の欄 (psz1・psz2・pv・日付・時刻・属性・組・書庫・まとまり)。
    fn file_fields(&self, attribs: u16) -> Vec<Store> {
        vec![
            long(self.at(NOTE + 4), self.at(NAME)),
            long(self.at(NOTE + 8), self.at(PREVIOUS)),
            long(self.at(NOTE + 16), self.order.user),
            word(self.at(NOTE + 24), self.entry.date),
            word(self.at(NOTE + 26), self.entry.time),
            word(self.at(NOTE + 28), attribs),
            word(self.at(NOTE + 30), self.cabinet.set),
            word(self.at(NOTE + 32), self.cabinet.index),
            word(self.at(NOTE + 34), self.entry.folder),
        ]
    }

    /// 写すかの答え。-1 は中止、0 は飛ばす、他は書き先。
    pub(super) fn asked(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        match reply.value {
            u32::MAX => self.fail(Fault::Abort),
            0 => self.next_entry(),
            target => {
                self.entry.target = target;
                self.pour(buffers)
            }
        }
    }

    /// 書き終えた。閉じることを知らせる (fdintCLOSE_FILE_INFO)。
    pub(super) fn close_entry(&mut self) -> Act {
        let mut stores = self.file_fields(self.entry.attribs & !RUN_AFTER);
        stores.push(long(self.at(NOTE), u32::from(self.entry.attribs & RUN_AFTER != 0)));
        stores.push(long(self.at(NOTE + 20), self.entry.target));
        // 知らせを受けた側が書き先を閉じる。
        self.entry.target = 0;
        self.call(Phase::TargetClosed, stores, Call::Notify { kind: 3 }, Vec::new())
    }

    /// 閉じることを知らせた。
    pub(super) fn target_closed(&mut self, reply: Reply<'_>) -> Act {
        match reply.value {
            u32::MAX => self.fail(Fault::Abort),
            0 => self.fail(Fault::Target),
            _ => self.closed(),
        }
    }

    /// 次のファイルへ。
    pub(super) fn closed(&mut self) -> Act {
        self.next_entry()
    }

    /// 終わりの位置が分かった。終わりを知らせる。
    pub(super) fn end_told(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let stores = vec![
            long(self.at(NOTE), reply.value),
            long(self.at(NOTE + 4), self.at(NAME)),
            long(self.at(NOTE + 8), self.at(PREVIOUS)),
            word(self.at(NOTE + 34), 0),
        ];
        self.call(Phase::Ended, stores, Call::Notify { kind: 5 }, Vec::new())
    }

    /// 終わりを知らせた。
    pub(super) fn ended(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        self.closing()
    }
}
