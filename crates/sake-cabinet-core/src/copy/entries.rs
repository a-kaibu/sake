//! ファイルの表を順に読み、写すかを尋ね、閉じることを知らせ、終わりを知らせる。

use super::opening::NAME_ROOM;
use super::{Act, Buffers, Call, Entry, Fault, Job, Note, Phase, Reply, SCRATCH, Store, long, name_and_next, word};

/// まとまりの番号のうち、前の書庫から続くファイル (中身は前の書庫の FDICopy が写す)。
const FROM_PREVIOUS: u16 = 0xfffd;
/// 次の書庫へ続くファイル。
pub(super) const TO_NEXT: u16 = 0xfffe;
/// 前の書庫から続き、次の書庫へも続くファイル。
pub(super) const FROM_PREVIOUS_TO_NEXT: u16 = 0xffff;
/// 属性の「閉じた後に実行する」の桁。
const RUN_AFTER: u16 = 0x40;
/// CFFILE の固定の欄の大きさ。
const ENTRY: u32 = 16;

impl Entry {
    /// 前の書庫から続くファイル。
    pub(super) const fn carried_over(self) -> bool {
        matches!(self.folder, FROM_PREVIOUS | FROM_PREVIOUS_TO_NEXT)
    }
}

impl Job {
    /// 今の書庫のまとまりの表で、`folder` が指すまとまりの番号。
    pub(super) const fn physical(&self, folder: u16) -> u16 {
        match folder {
            FROM_PREVIOUS | FROM_PREVIOUS_TO_NEXT => 0,
            TO_NEXT => self.cabinet.folders.saturating_sub(1),
            number => number,
        }
    }

    /// ファイルの数を知らせる (fdintENUMERATE)。
    pub(super) fn list_told(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let mut stores = self.named_fields();
        stores.push(long(self.note(Note::Count), self.cabinet.table));
        stores.push(word(self.note(Note::Folder), self.cabinet.files));
        self.call(Phase::Listed, stores, Call::Notify { kind: 5 }, Vec::new())
    }

    /// ファイルの数か、前の書庫から続くファイルを知らせた。-1 は中止、他は次のファイルへ (guest/fdipartial.golden の abort・other)。
    pub(super) fn listed(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        self.next_entry()
    }

    /// 次のファイル。残りが無ければ終わりを知らせる。
    pub(super) fn next_entry(&mut self) -> Act {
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
        let Some((name, after)) = name_and_next(reply.read(), self.position) else {
            return self.fail(Fault::Corrupt);
        };
        let mut bytes = name.to_vec();
        bytes.push(0);
        let stores = vec![Store { at: self.at(self.places().name), bytes }];
        let file = self.tables();
        self.call(Phase::EntrySought, stores, Call::Seek { file, offset: after, origin: 0 }, Vec::new())
    }

    /// 次の欄の位置へ動いた。まとまりの番号が範囲の中なら写すかを尋ねる。
    pub(super) fn entry_sought(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        if let Some(current) = self.seeking() {
            return self.found(buffers, current);
        }
        if self.continued {
            // 後の書庫の表は、前の書庫から続くファイルの間だけ読み進める。
            if !self.entry.carried_over() {
                return self.stop();
            }
        } else if self.entry.carried_over() {
            return self.tell_partial();
        } else if self.entry.folder != TO_NEXT && self.entry.folder >= self.cabinet.folders {
            return self.next_entry();
        }
        let mut stores = self.file_fields(self.entry.attribs);
        stores.push(long(self.note(Note::Count), self.entry.size));
        self.call(Phase::Asked, stores, Call::Notify { kind: 2 }, Vec::new())
    }

    /// 後の書庫の表で、前の書庫から続かないファイルが出た。終わりの知らせの psz2 は前の書庫の名前になる。
    fn stop(&mut self) -> Act {
        match self.tell(Phase::EndTold) {
            Act::Call { mut stores, call, loads } => {
                stores.push(self.address(self.note(Note::Second), u64::from(self.at(self.places().previous))));
                Act::Call { stores, call, loads }
            }
            end @ (Act::Done { .. } | Act::Refused(_)) => end,
        }
    }

    /// 前の書庫から続くファイルを知らせる (fdintPARTIAL_FILE)。psz2 と psz3 は前の書庫とそのディスクの名前。
    fn tell_partial(&mut self) -> Act {
        let mut stores = self.file_fields(self.entry.attribs);
        stores.push(long(self.note(Note::Count), self.entry.size));
        stores.push(self.address(self.note(Note::Third), u64::from(self.at(self.places().previous_disk))));
        self.call(Phase::PartialTold, stores, Call::Notify { kind: 1 }, Vec::new())
    }

    /// ファイルの知らせに共通の欄 (psz1・psz2・pv・日付・時刻・属性・組・書庫・まとまり)。
    fn file_fields(&self, attribs: u16) -> Vec<Store> {
        vec![
            self.address(self.note(Note::First), u64::from(self.at(self.places().name))),
            self.address(self.note(Note::Second), u64::from(self.at(self.places().previous))),
            self.address(self.note(Note::User), self.order.user),
            word(self.note(Note::Date), self.entry.date),
            word(self.note(Note::Time), self.entry.time),
            word(self.note(Note::Attribs), attribs),
            word(self.note(Note::Set), self.cabinet.set),
            word(self.note(Note::Cabinet), self.cabinet.index),
            word(self.note(Note::Folder), self.entry.folder),
        ]
    }

    /// 写すかの答え。-1 は中止、0 は飛ばす、他は書き先。
    pub(super) fn asked(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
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
        if core::mem::take(&mut self.quiet) {
            let previous = self.note(Note::Second);
            stores.retain(|store| store.at != previous);
        }
        stores.push(long(self.note(Note::Count), u32::from(self.entry.attribs & RUN_AFTER != 0)));
        stores.push(self.address(self.note(Note::File), u64::from(self.entry.target)));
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
        let mut stores = vec![long(self.note(Note::Count), reply.value), self.address(self.note(Note::First), u64::from(self.at(self.places().name))), word(self.note(Note::Folder), 0)];
        // 後の書庫の表を読み終えたときは、psz2 は直前の知らせのまま (guest/fdinext.golden の qb.second.skip)。
        if !self.continued {
            stores.push(self.address(self.note(Note::Second), u64::from(self.at(self.places().previous))));
        }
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
