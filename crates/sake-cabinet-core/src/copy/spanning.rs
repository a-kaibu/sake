//! 次の書庫を開いて読み続ける (fdintNEXT_CABINET)。
//!
//! Windows 実機 (guest/fdinext.golden・fdinext2.golden) で測った順は次のとおり。
//! 1. ブロックが書庫の終わりで切れていたら (cbUncomp が 0)、書庫を二つとも閉じて知らせる (kind 4)。呼び出し側は psz3 の
//!    パスを書き換えてよい。-1 は中止。
//! 2. 次の書庫を二度開き、初めの書庫と同じに読む。開けなければ 1、書庫でなければ 2、版が違えば 3、壊れていれば 4、組か順が
//!    違えば 10 を fdie に入れて 1 へ戻る。
//! 3. 書庫を知らせ (kind 0)、まとまりの見出しを読んで中身の位置へ動き、ファイルの表を今のファイルまで読み、ブロックの続きを
//!    入力の置き場の後ろへ読む。
//! 4. 今のファイルの後は次の書庫の表を読み続け、前の書庫から続くファイルを尋ね、他のファイルが出たら終わる。
//!
//! 三つ以上の書庫にまたがるブロックは展開できない (MDI_FAIL)。圧縮なしと MSZIP は二つ目で止め、LZX は三つ目まで読む。

use sake_save::Save;

use super::{Act, Buffers, Call, Entry, Fault, Job, Load, Method, NEXT, NEXT_DISK, NOTE, PREVIOUS, Phase, Reply, SCRATCH, Store, long, text, word};

/// 呼び出し側が書き換えるパスの置き場 (名前を読む置き場の後ろ半分で、知らせの間は使わない)。
pub(super) const PATH: u32 = SCRATCH + 0x100;
/// パスと名前の置き場の長さ。
const TEXT_ROOM: u32 = 0x100;
/// 次の書庫の名前を読む前に消す、前後の書庫の名前の置き場の長さ。
const NAMES: [u8; 0x420] = [0; 0x420];
/// 次の書庫がある旗。
const NEXT_FLAG: u16 = 2;

/// 次の書庫へ移る途中の所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// 書庫を閉じて、知らせる。
    #[save(1)]
    Leaving,
    /// 次の書庫を開いて読んでいる。
    #[save(2)]
    Opening,
    /// 次の書庫の表から今のファイルを探している。
    #[save(3)]
    Seeking {
        /// 今のファイル。
        #[save(1)]
        current: Entry,
    },
}

/// 次の書庫。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Next {
    /// 所。
    #[save(1)]
    stage: Stage,
    /// 書庫の名前。
    #[save(2)]
    name: Vec<u8>,
    /// ディスクの名前。
    #[save(3)]
    disk: Vec<u8>,
    /// 前の書庫の組の番号。
    #[save(4)]
    set: u16,
    /// 次の書庫の番号。
    #[save(5)]
    index: u16,
    /// 知らせる失敗の番号。
    #[save(6)]
    error: u32,
}

/// NUL で終わる文字列と NUL。
fn terminated(bytes: &[u8]) -> Vec<u8> {
    let mut whole = bytes.to_vec();
    whole.push(0);
    whole
}

impl Job {
    /// 今の書庫に次の書庫がある。
    pub(super) const fn continues(&self) -> bool {
        self.cabinet.flags & NEXT_FLAG != 0
    }

    /// 次の書庫を開いて読んでいる間の所。
    pub(super) fn opening_next(&self) -> bool {
        matches!(self.next.as_ref().map(|next| next.stage), Some(Stage::Opening))
    }

    /// 今の書庫を閉じ始める。初めの閉じる呼び出しで、次の書庫とディスクの名前も読む。
    pub(super) fn leave(&mut self) -> Act {
        let index = self.cabinet.index.saturating_add(1);
        self.next = Some(Next { stage: Stage::Leaving, name: Vec::new(), disk: Vec::new(), set: self.cabinet.set, index, error: 0 });
        let loads = vec![Load { at: self.at(NEXT), len: TEXT_ROOM }, Load { at: self.at(NEXT_DISK), len: TEXT_ROOM }];
        let Some(file) = (!self.open.is_empty()).then(|| self.open.remove(0)) else {
            return self.fail(Fault::Corrupt);
        };
        self.call(Phase::Leaving, Vec::new(), Call::Close { file }, loads)
    }

    /// 書庫を一つ閉じた。残りも閉じてから知らせる。
    pub(super) fn leaving(&mut self, reply: Reply<'_>) -> Act {
        if let (Some(next), [name, disk]) = (self.next.as_mut(), reply.loaded) {
            next.name = text(name).unwrap_or_default().to_vec();
            next.disk = text(disk).unwrap_or_default().to_vec();
        }
        if self.open.is_empty() {
            return self.announce();
        }
        let file = self.open.remove(0);
        self.call(Phase::Leaving, Vec::new(), Call::Close { file }, Vec::new())
    }

    /// 次の書庫を開けなかったので、開いた分を閉じて知らせ直す。
    pub(super) fn retry(&mut self, fault: Fault) -> Act {
        let Some(next) = self.next.as_mut() else {
            return self.fail(Fault::Corrupt);
        };
        next.stage = Stage::Leaving;
        next.error = fault.code();
        self.names = 0;
        if self.open.is_empty() {
            return self.announce();
        }
        let file = self.open.remove(0);
        self.call(Phase::Leaving, Vec::new(), Call::Close { file }, Vec::new())
    }

    /// 次の書庫を知らせる (fdintNEXT_CABINET)。iFolder は直前のファイルの知らせのまま (guest/fdinext2.golden の lb.skip.two)。
    fn announce(&mut self) -> Act {
        let Some(next) = self.next.as_ref() else {
            return self.fail(Fault::Corrupt);
        };
        let stores = vec![
            Store { at: self.at(NEXT), bytes: terminated(&next.name) },
            Store { at: self.at(NEXT_DISK), bytes: terminated(&next.disk) },
            Store { at: self.at(PATH), bytes: terminated(&self.path) },
            long(self.at(NOTE), self.entry.size),
            long(self.at(NOTE + 4), self.at(NEXT)),
            long(self.at(NOTE + 8), self.at(NEXT_DISK)),
            long(self.at(NOTE + 12), self.at(PATH)),
            long(self.at(NOTE + 16), self.order.user),
            word(self.at(NOTE + 30), next.set),
            word(self.at(NOTE + 32), next.index),
            long(self.at(NOTE + 36), next.error),
        ];
        let loads = vec![Load { at: self.at(PATH), len: TEXT_ROOM }];
        self.call(Phase::NextTold, stores, Call::Notify { kind: 4 }, loads)
    }

    /// 次の書庫を知らせた。-1 は中止、他はパスと名前をつないで開く。
    pub(super) fn next_told(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        let path = text(reply.part(0));
        let Some(next) = self.next.as_mut() else {
            return self.fail(Fault::Corrupt);
        };
        next.stage = Stage::Opening;
        let Some(path) = path else {
            return self.retry(Fault::NotFound);
        };
        let mut open = path.to_vec();
        open.extend_from_slice(&next.name);
        if open.len() >= super::PATH_ROOM {
            return self.retry(Fault::NotFound);
        }
        self.path = path.to_vec();
        open.push(0);
        let stores = vec![Store { at: self.at(SCRATCH), bytes: open }];
        self.call(Phase::Opened, stores, Call::Open, Vec::new())
    }

    /// 次の書庫の見出しが、前の書庫の次のものである。
    pub(super) fn follows(&self) -> bool {
        self.next.as_ref().is_none_or(|next| next.set == self.cabinet.set && next.index == self.cabinet.index)
    }

    /// 次の書庫の見出しを受けたので、前の書庫の名前を消してから `act` をする。
    pub(super) fn forget_names(&self, act: Act) -> Act {
        match act {
            Act::Call { mut stores, call, loads } => {
                stores.insert(0, Store { at: self.at(PREVIOUS), bytes: NAMES.to_vec() });
                Act::Call { stores, call, loads }
            }
            end @ (Act::Done { .. } | Act::Refused(_)) => end,
        }
    }

    /// 次の書庫を知らせた後、まとまりの見出しへ動く。
    pub(super) fn next_folder(&mut self) -> Act {
        let file = self.contents();
        let at = self.cabinet.folder_table;
        self.seek(Phase::NextFolderSought, file, at, 0)
    }

    /// まとまりの見出しの位置へ動いた。
    pub(super) fn next_folder_sought(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let file = self.contents();
        let size = 8_u32.saturating_add(u32::from(self.cabinet.folder_reserve));
        self.read(Phase::NextFolderRead, file, buffers.folder_at, size)
    }

    /// まとまりの見出しを読んだ。展開の状態は前の書庫から持ち越し、中身の位置へ動く。
    pub(super) fn next_folder_read(&mut self, reply: Reply<'_>) -> Act {
        let size = 8_u32.saturating_add(u32::from(self.cabinet.folder_reserve));
        let Some([d0, d1, d2, d3]) = reply.exactly(size).and_then(|bytes| <[u8; 4]>::try_from(bytes.get(..4)?).ok()) else {
            return self.fail(Fault::Corrupt);
        };
        let data = u32::from_le_bytes([d0, d1, d2, d3]);
        if let Some(folder) = self.folder.as_mut() {
            folder.number = 0;
            folder.data = data;
        }
        let file = self.contents();
        self.seek(Phase::NextDataSought, file, data, 0)
    }

    /// 中身の位置へ動いた。次の書庫の表から今のファイルを探す。
    pub(super) fn next_data_sought(&mut self, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let current = self.entry;
        let Some(next) = self.next.as_mut() else {
            return self.fail(Fault::Corrupt);
        };
        next.stage = Stage::Seeking { current };
        self.next_entry()
    }

    /// 次の書庫の表で読んだ欄が `current` なら、そのファイルとして続きのブロックを読む。違えば次の欄を読む。
    pub(super) fn found(&mut self, buffers: &Buffers, current: Entry) -> Act {
        let read = self.entry;
        let start = |entry: Entry| entry.offset.saturating_add(entry.left).saturating_sub(entry.size);
        if !read.from_previous() || read.size != current.size || read.offset != start(current) {
            self.entry = current;
            if self.files == 0 {
                return self.fail(Fault::Corrupt);
            }
            return self.next_entry();
        }
        self.entry = Entry { folder: read.folder, date: read.date, time: read.time, attribs: read.attribs, ..current };
        self.next = None;
        self.continued = true;
        self.quiet = true;
        self.unlock_folder(buffers)
    }

    /// 次の書庫の表から探しているファイル。
    pub(super) fn seeking(&self) -> Option<Entry> {
        match self.next.as_ref()?.stage {
            Stage::Seeking { current } => Some(current),
            Stage::Leaving | Stage::Opening => None,
        }
    }

    /// 切れたブロックを一つ持った。三つ目の書庫の前で、展開できないことを決める。
    pub(super) fn split(&mut self, buffers: &Buffers, packed: u32) -> Act {
        self.pieces = self.pieces.saturating_add(1);
        self.held = self.held.saturating_add(packed);
        match (self.pieces, buffers.method) {
            (1, _) => self.leave(),
            // LZX は二つ目の後に次のブロックの見出しを読もうとし、読めずに三つ目の書庫へ移る (guest/fdinext2.golden の lx.all)。
            (2, Some(Method::Lzx { .. })) => {
                let file = self.contents();
                let size = 8_u32.saturating_add(u32::from(self.cabinet.data_reserve));
                self.read(Phase::PastPiece, file, buffers.data_at, size)
            }
            _ => self.fail(Fault::Decompress),
        }
    }
}
