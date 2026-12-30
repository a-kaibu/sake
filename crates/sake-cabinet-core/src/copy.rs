//! FDICopy の手順。
//!
//! 手順はゲストの関数を一つ呼ぶたびに止まり、戻り値と読んだバイトを受けて次の一手を答える。ゲストのメモリも関数も名指さないので、
//! 試験はメモリと書庫を値で持つ相手を書いて動かせる。状態は欄に番号を持つ値だけなので、呼び出しの途中でも保存できる。
//!
//! Windows 実機 (guest/fdicopy.golden) で測った順は次のとおり。
//! 1. 書庫を二度開く (初めは表を読み、後はまとまりの中身を読む)。見出しの 36 バイト、予備の場所の大きさと中身、まとまりと
//!    ブロックの見出しの置き場、前と次の書庫の名前を読み、ファイルの表の位置へ動く。
//! 2. 書庫の知らせ (kind 0)、ファイルの数の知らせ (kind 5)。ファイルごとに 16 バイトと名前を読み、写すかを尋ね (kind 2)、
//!    まとまりを読んで展開して書き、閉じることを知らせる (kind 3)。
//! 3. 終わりの知らせ (kind 5) をして、開いた書庫を閉じる。

mod entries;
mod folder;
mod layout;
mod method;
mod opening;
mod reserve;
mod spanning;

pub use layout::{Decrypt, Note, Places, address, noted, places};
pub use opening::{OPEN_FLAGS, OPEN_MODE};

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use crate::lzx::Lzx;

mod state;
use state::{Phase, Cabinet, Entry, Folder};

mod types;
pub use method::{Method, Room};
pub use types::{Fault, Buffers, Load, Store, Call, Refusal, Act, Reply, Order};

/// HFDI のブロックの中の置き場。読んだものを受ける (0x200 バイト)。
pub const SCRATCH: u32 = 0;
/// 知らせの構造体 (FDINOTIFICATION)。
pub const NOTE: u32 = 0x200;
/// 書庫を開く名前の長さの上限 (NUL を含めて置き場の 0x200 バイト)。
pub const PATH_ROOM: usize = 0x200;

/// FDICopy の一回の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    order: Order,
    phase: Phase,
    /// 開いた書庫 (開けた順)。
    open: Vec<u32>,
    cabinet: Cabinet,
    /// 表を読む側の位置。
    position: u32,
    /// まだ読んでいない書庫の名前の数。
    names: u8,
    /// まだ読んでいないファイルの数。
    files: u16,
    entry: Entry,
    folder: Option<Folder>,
    /// 読んだブロックの見出し (cbData・cbUncomp・検査の数の順)。
    block: Vec<u8>,
    /// 閉じた後に答える失敗。
    fault: Option<Fault>,
    /// 版の誤りの版。
    version: u32,
    /// LZX のまとまりの展開の状態。
    lzx: Option<Lzx>,
    /// 移る途中の次の書庫。
    next: Option<spanning::Next>,
    /// 入力の置き場に持つ、切れたブロックの前の部分のバイト数。
    held: u32,
    /// 持っている部分の数。
    pieces: u8,
    /// ファイルの表は後の書庫のもの。
    continued: bool,
    /// 次に閉じるファイルは書庫を移ったもので、知らせの psz2 を書かない。
    quiet: bool,
    /// 次の書庫を開くパス。呼び出し側が書き換える。
    path: Vec<u8>,
}

impl Job {
    /// 新しい呼び出し。
    #[must_use]
    pub fn new(order: Order) -> Self {
        let path = order.folder_path.clone();
        Self { order, phase: Phase::Start, open: Vec::new(), cabinet: Cabinet::default(), position: 0, names: 0, files: 0, entry: Entry::default(), folder: None, block: Vec::new(), fault: None, version: 0, lzx: None, next: None, held: 0, pieces: 0, continued: false, quiet: false, path }
    }

    /// 呼んだプログラムの番地の幅。
    #[must_use]
    pub const fn word(&self) -> sake_winapi::word::Word {
        self.order.word
    }

    /// 前の一手の答えを受けて、次の一手を答える。初めの呼び出しの答えは読まない。
    ///
    /// # 契約
    /// - 後: 終わりを答える前に、開いた書庫と書き先を閉じる @test(every_failure_closes_what_was_opened)
    /// - 失敗: 変えうる self, buffers — 答えの `Act` が失敗を持つ
    pub fn resume(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        match self.phase {
            Phase::Start => self.start(),
            Phase::Opened => self.opened(reply),
            Phase::Reopened => self.reopened(reply),
            Phase::Header => self.header(buffers, reply),
            Phase::ReserveSizes => self.reserve_sizes(buffers, reply),
            Phase::ReserveFreed => self.reserve_room(buffers),
            Phase::ReserveAllocated => self.reserve_allocated(buffers, reply),
            Phase::ReserveRead => self.reserve_read(buffers, reply),
            Phase::FolderRoom => self.folder_room(buffers, reply),
            Phase::DataRoom => self.data_room(buffers, reply),
            Phase::Told => self.told(reply),
            Phase::NameRead => self.name_read(reply),
            Phase::NameSkipped => self.tell(Phase::Told),
            Phase::TableSought => self.table_sought(reply),
            Phase::Informed => self.informed(buffers, reply),
            Phase::Unlocked => self.unlocked(reply),
            Phase::ListTold => self.list_told(reply),
            Phase::Listed | Phase::PartialTold => self.listed(reply),
            Phase::EntryRead => self.entry_read(reply),
            Phase::EntryTold => self.entry_told(reply),
            Phase::EntryName => self.entry_name(reply),
            Phase::EntrySought => self.entry_sought(buffers, reply),
            Phase::Asked => self.asked(buffers, reply),
            Phase::FolderSought => self.folder_sought(buffers, reply),
            Phase::FolderRead => self.folder_read(reply),
            Phase::DataSought => self.data_sought(buffers, reply),
            Phase::WorkFreed => self.work_freed(buffers),
            Phase::WorkAllocated => self.work_allocated(buffers, reply),
            Phase::WorkGivenBack => self.work_given_back(buffers),
            Phase::WindowGivenBack => self.window_given_back(buffers),
            Phase::FolderUnlocked => self.folder_unlocked(buffers, reply),
            Phase::BlockHeader => self.block_header(buffers, reply),
            Phase::BlockData => self.block_data(buffers, reply),
            Phase::BlockUnlocked => self.block_unlocked(buffers, reply),
            Phase::Written => self.written(buffers, reply),
            Phase::TargetClosed => self.target_closed(reply),
            Phase::Closed => self.closed(),
            Phase::Leaving => self.leaving(reply),
            Phase::NextTold => self.next_told(reply),
            Phase::NextFolderSought => self.folder_header(buffers, reply, Phase::NextFolderRead),
            Phase::NextFolderRead => self.next_folder_read(reply),
            Phase::NextDataSought => self.next_data_sought(reply),
            Phase::PastPiece => self.leave(),
            Phase::EndTold => self.end_told(reply),
            Phase::Ended => self.ended(reply),
            Phase::Closing => self.closing(),
            Phase::Done => Act::Done { fault: None },
        }
    }

    /// HFDI のブロックの中の番地。
    const fn at(&self, offset: u32) -> u32 {
        self.order.block.wrapping_add(offset)
    }

    /// 幅の置き場。
    const fn places(&self) -> Places {
        places(self.order.word)
    }

    /// 知らせの構造体の欄の番地。
    const fn note(&self, field: Note) -> u32 {
        self.at(noted(field, self.order.word))
    }

    /// 復号の知らせの構造体の欄の番地。
    const fn decrypt(&self, field: Decrypt) -> u32 {
        self.at(self.places().decrypt.wrapping_add(field.offset(self.order.word)))
    }

    /// 番地の欄へ書くもの。
    fn address(&self, at: u32, value: u64) -> Store {
        address(at, value, self.order.word)
    }

    /// 呼び出しの一手。
    const fn call(&mut self, next: Phase, stores: Vec<Store>, call: Call, loads: Vec<Load>) -> Act {
        self.phase = next;
        Act::Call { stores, call, loads }
    }

    /// `at` へ `len` バイトを読み、そのバイトを受ける。
    fn read(&mut self, next: Phase, file: u32, at: u32, len: u32) -> Act {
        self.call(next, Vec::new(), Call::Read { file, at, len }, vec![Load { at, len }])
    }

    /// 位置を動かす。
    const fn seek(&mut self, next: Phase, file: u32, offset: u32, origin: u32) -> Act {
        self.call(next, Vec::new(), Call::Seek { file, offset, origin }, Vec::new())
    }

    /// 表を読む側の書庫。
    fn tables(&self) -> u32 {
        self.open.first().copied().absent(Absent::Unset, u32::MAX)
    }

    /// 中身を読む側の書庫。
    fn contents(&self) -> u32 {
        self.open.get(1).copied().absent(Absent::Unset, u32::MAX)
    }

    /// 失敗。書き先と書庫を閉じてから答える。
    fn fail(&mut self, fault: Fault) -> Act {
        self.fail_with(fault, 0)
    }

    /// 版を添えた失敗。
    fn fail_with(&mut self, fault: Fault, version: u32) -> Act {
        // 次の書庫を開けないときは、中止せずに呼び出し側へ知らせ直す。
        if self.opening_next() && matches!(fault, Fault::NotFound | Fault::NotCabinet | Fault::Version | Fault::Corrupt | Fault::WrongCabinet | Fault::Reserve) {
            return self.retry(fault);
        }
        self.fault = Some(fault);
        self.version = version;
        if self.entry.target != 0 {
            let file = core::mem::take(&mut self.entry.target);
            return self.call(Phase::Closing, Vec::new(), Call::Close { file }, Vec::new());
        }
        self.closing()
    }

    /// 書庫を開けた順に閉じて、終わりを答える。
    fn closing(&mut self) -> Act {
        if self.open.is_empty() {
            self.phase = Phase::Done;
            return Act::Done { fault: self.fault.map(|fault| (fault, self.version)) };
        }
        let file = self.open.remove(0);
        self.call(Phase::Closing, Vec::new(), Call::Close { file }, Vec::new())
    }
}

/// 2 バイトの小さい端の値を `at` へ書くもの。
fn word(at: u32, value: u16) -> Store {
    Store { at, bytes: value.to_le_bytes().to_vec() }
}

/// 4 バイトの小さい端の値を `at` へ書くもの。
fn long(at: u32, value: u32) -> Store {
    Store { at, bytes: value.to_le_bytes().to_vec() }
}

/// 読んだバイトの初めの名前と、`position` に置かれたその名前の次の位置。NUL が無いか位置が 32 ビットを超えれば `None`。
fn name_and_next(bytes: &[u8], position: u32) -> Option<(&[u8], u32)> {
    let name = text(bytes)?;
    let after = u32::try_from(name.len()).ok()?.checked_add(1)?;
    Some((name, position.checked_add(after)?))
}

/// NUL で終わる文字列の、NUL の前。
fn text(bytes: &[u8]) -> Option<&[u8]> {
    bytes.split(|&byte| byte == 0).next().filter(|before| before.len() < bytes.len())
}

/// 試験と Kani の証明。
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
