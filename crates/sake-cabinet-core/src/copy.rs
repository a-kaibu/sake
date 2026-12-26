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
mod opening;
mod reserve;
mod spanning;

pub use opening::{OPEN_FLAGS, OPEN_MODE};

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use crate::lzx::Lzx;

/// HFDI のブロックの中の置き場。読んだものを受ける (0x200 バイト)。
pub const SCRATCH: u32 = 0;
/// 知らせの構造体 (FDINOTIFICATION)。
pub const NOTE: u32 = 0x200;
/// ファイルの名前。
const NAME: u32 = 0x228;
/// 前の書庫の名前。
const PREVIOUS: u32 = 0x328;
/// 次の書庫の名前。
const NEXT: u32 = 0x428;
/// 次のディスクの名前。
const NEXT_DISK: u32 = 0x528;
/// 復号の知らせの構造体 (FDIDECRYPT)。
pub const DECRYPT: u32 = 0x628;
/// 前の書庫のディスクの名前。
const PREVIOUS_DISK: u32 = 0x648;
/// 書庫を開く名前の長さの上限 (NUL を含めて置き場の 0x200 バイト)。
pub const PATH_ROOM: usize = 0x200;

/// FDIERROR の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Fault {
    /// 書庫を開けない。
    #[save(1)]
    NotFound,
    /// 書庫でない。
    #[save(2)]
    NotCabinet,
    /// 受けない版。
    #[save(3)]
    Version,
    /// 壊れた書庫。
    #[save(4)]
    Corrupt,
    /// 置き場を得られない。
    #[save(5)]
    Alloc,
    /// 受けない圧縮の種類。
    #[save(6)]
    Compression,
    /// 展開できない。
    #[save(7)]
    Decompress,
    /// 書けない。
    #[save(8)]
    Target,
    /// 前の書庫と予備の場所が違う。
    #[save(9)]
    Reserve,
    /// 次の書庫の組か順が違う。
    #[save(10)]
    WrongCabinet,
    /// 呼び出し側が止めた。
    #[save(11)]
    Abort,
}

/// 展開の方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Method {
    /// 圧縮しない。
    #[save(1)]
    Stored,
    /// MSZIP。
    #[save(2)]
    MsZip,
    /// LZX。
    #[save(3)]
    Lzx {
        /// 窓の大きさの指数 (typeCompress の上の 8 ビット)。
        #[save(1)]
        window: u8,
    },
}

/// 作業の置き場の一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// この大きさを得る。
    Alloc(u32),
    /// 揃った。
    Ready,
    /// 窓の大きさが扱える範囲の外なので、得た分を返して失敗する。
    BadWindow,
}

impl Method {
    /// `index` 番目の作業の置き場。初めの二つが入力と出力。大きさは Windows の cabinet.dll が求めるもの (guest/fdilzx.golden の alloc)。
    #[must_use]
    pub fn room(self, index: usize) -> Room {
        let sizes: &[u32] = match self {
            Self::Stored => &[0x8000, 0x8000],
            Self::MsZip => &[0x800c, 0x8000, 0x10, 0x22b4],
            Self::Lzx { window } => match (index, window) {
                (4, 15..=21) => return Room::Alloc(1_u32.wrapping_shl(u32::from(window)).saturating_add(0x105)),
                (4, _) => return Room::BadWindow,
                (5.., _) => return Room::Ready,
                _ => &[0x9804, 0x8000, 0x2c, 0x2efc],
            },
        };
        match sizes.get(index) {
            Some(&size) => Room::Alloc(size),
            None => Room::Ready,
        }
    }
}

/// HFDI が呼び出しをまたいで持つ置き場。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Buffers {
    /// 見出しの予備の場所の大きさ。
    #[save(1)]
    header_size: u32,
    /// 見出しの予備の場所の置き場 (無ければ 0)。
    #[save(2)]
    header_at: u32,
    /// 初めの書庫のまとまりとブロックの予備の大きさ。
    #[save(3)]
    sizes: Option<[u8; 2]>,
    /// まとまりの見出しの置き場 (無ければ 0)。
    #[save(4)]
    folder_at: u32,
    /// ブロックの見出しの置き場 (無ければ 0)。
    #[save(5)]
    data_at: u32,
    /// 作業の置き場の方式。
    #[save(6)]
    method: Option<Method>,
    /// 作業の置き場。
    #[save(7)]
    work: Vec<u32>,
    /// 作業の置き場を得たまとまりの typeCompress。上のビットだけが違っても作り直す (guest/fdilzx.golden の first.byte)。
    #[save(8, absent = None)]
    kind: Option<u16>,
}

impl Buffers {
    /// 返すべき置き場の番地。
    #[must_use]
    pub fn owned(&self) -> Vec<u32> {
        let mut owned = self.work.clone();
        for at in [self.folder_at, self.data_at, self.header_at] {
            if at != 0 {
                owned.push(at);
            }
        }
        owned
    }
}

/// ゲストのメモリから読む所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Load {
    /// 番地。
    #[save(1)]
    pub at: u32,
    /// 長さ。
    #[save(2)]
    pub len: u32,
}

/// ゲストのメモリへ書くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    /// 番地。
    pub at: u32,
    /// バイト。
    pub bytes: Vec<u8>,
}

/// 呼ぶゲストの関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// pfnopen。名前は [`SCRATCH`] に置いてある。
    Open,
    /// pfnread。
    Read {
        /// ファイル。
        file: u32,
        /// 受ける番地。
        at: u32,
        /// 長さ。
        len: u32,
    },
    /// pfnwrite。
    Write {
        /// ファイル。
        file: u32,
        /// 書く番地。
        at: u32,
        /// 長さ。
        len: u32,
    },
    /// pfnclose。
    Close {
        /// ファイル。
        file: u32,
    },
    /// pfnseek。
    Seek {
        /// ファイル。
        file: u32,
        /// 位置。
        offset: u32,
        /// 基準 (0 は先頭、1 は今の位置)。
        origin: u32,
    },
    /// pfnalloc。
    Alloc {
        /// 大きさ。
        size: u32,
    },
    /// pfnfree。
    Free {
        /// 番地。
        at: u32,
    },
    /// pfnfdin。構造体は [`NOTE`] にある。
    Notify {
        /// 知らせの種類。
        kind: u32,
    },
    /// pfnfdid。構造体は [`DECRYPT`] にある。
    Decrypt,
}

/// 扱わない書庫。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Quantum のまとまり。
    Quantum,
}

/// 次の一手。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// `stores` を書いて `call` を呼び、戻ったら `loads` を読んで [`Job::resume`] に渡す。
    Call {
        /// 呼ぶ前に書くもの。
        stores: Vec<Store>,
        /// 呼ぶ関数。
        call: Call,
        /// 戻った後に読む所。
        loads: Vec<Load>,
    },
    /// 終わり。`fault` があれば ERF に書いて FALSE、無ければ TRUE。
    Done {
        /// 失敗の番号と、版の誤りなら版。
        fault: Option<(Fault, u32)>,
    },
    /// 扱わない書庫。
    Refused(Refusal),
}

/// 呼んだ関数の答え。
#[derive(Clone, Copy, Debug)]
pub struct Reply<'a> {
    /// 戻り値。
    pub value: u32,
    /// 頼まれた所を読んだバイト (順)。
    pub loaded: &'a [Vec<u8>],
}

impl<'a> Reply<'a> {
    /// `at` 番目に読んだもの。
    fn part(&self, at: usize) -> &'a [u8] {
        self.loaded.get(at).map(Vec::as_slice).absent(Absent::PastEnd, &[])
    }

    /// pfnread が読んだと答えた分。
    fn read(&self) -> &'a [u8] {
        let all = self.part(0);
        match usize::try_from(self.value) {
            Ok(count) => all.get(..count).absent(Absent::OutOfRange, &[]),
            Err(core::num::TryFromIntError { .. }) => &[],
        }
    }

    /// pfnread が `N` バイトを読んだならその値。
    fn array<const N: usize>(&self) -> Option<[u8; N]> {
        <[u8; N]>::try_from(self.read()).ok()
    }

    /// pfnread が `len` バイトを読んだならそのバイト。
    fn exactly(&self, len: u32) -> Option<&'a [u8]> {
        if self.value == len { Some(self.read()) } else { None }
    }
}

/// FDICopy の引数のうち、手順が使うもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Order {
    /// HFDI のブロックの番地。
    #[save(1)]
    pub block: u32,
    /// 開く名前 (パスと書庫の名前をつないだもの。NUL は含まない)。
    #[save(2)]
    pub open: Vec<u8>,
    /// 書庫のパスの番地 (知らせの psz3)。
    #[save(3)]
    pub path: u32,
    /// pvUser。
    #[save(4)]
    pub user: u32,
    /// 復号の関数が渡された。
    #[save(5)]
    pub decrypt: bool,
    /// 書庫のパス (次の書庫を開くとき)。
    #[save(6, absent = Vec::new())]
    pub folder_path: Vec<u8>,
}

/// 手順の今の所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Phase {
    #[save(1)]
    Start,
    #[save(2)]
    Opened,
    #[save(3)]
    Reopened,
    #[save(4)]
    Header,
    #[save(5)]
    ReserveSizes,
    #[save(6)]
    ReserveFreed,
    #[save(7)]
    ReserveAllocated,
    #[save(8)]
    ReserveRead,
    #[save(9)]
    FolderRoom,
    #[save(10)]
    DataRoom,
    #[save(11)]
    Told,
    #[save(12)]
    NameRead,
    #[save(13)]
    NameSkipped,
    #[save(14)]
    TableSought,
    #[save(15)]
    Informed,
    #[save(16)]
    Unlocked,
    #[save(17)]
    ListTold,
    #[save(18)]
    Listed,
    #[save(19)]
    EntryRead,
    #[save(20)]
    EntryTold,
    #[save(21)]
    EntryName,
    #[save(22)]
    EntrySought,
    #[save(23)]
    Asked,
    #[save(24)]
    FolderSought,
    #[save(25)]
    FolderRead,
    #[save(26)]
    DataSought,
    #[save(27)]
    WorkFreed,
    #[save(28)]
    WorkAllocated,
    #[save(29)]
    WorkGivenBack,
    #[save(30)]
    FolderUnlocked,
    #[save(31)]
    BlockHeader,
    #[save(32)]
    BlockData,
    #[save(33)]
    BlockUnlocked,
    #[save(34)]
    Written,
    #[save(35)]
    TargetClosed,
    #[save(36)]
    Closed,
    #[save(37)]
    EndTold,
    #[save(38)]
    Ended,
    #[save(39)]
    Closing,
    #[save(40)]
    Done,
    /// 窓の大きさが扱えないまとまりの置き場を返した。
    #[save(41)]
    WindowGivenBack,
    /// 前の書庫から続くファイルを知らせた。
    #[save(42)]
    PartialTold,
    /// 次の書庫へ移るために書庫を閉じた。
    #[save(43)]
    Leaving,
    /// 次の書庫を知らせた。
    #[save(44)]
    NextTold,
    /// 次の書庫のまとまりの見出しへ動いた。
    #[save(45)]
    NextFolderSought,
    /// その見出しを読んだ。
    #[save(46)]
    NextFolderRead,
    /// 中身の位置へ動いた。
    #[save(47)]
    NextDataSought,
    /// 切れたブロックの後の見出しを読もうとした。
    #[save(48)]
    PastPiece,
}

/// 見出しのうち、手順が使うもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
struct Cabinet {
    /// ファイルの表の位置。
    #[save(1)]
    table: u32,
    /// まとまりの数。
    #[save(2)]
    folders: u16,
    /// ファイルの数。
    #[save(3)]
    files: u16,
    /// 旗。
    #[save(4)]
    flags: u16,
    /// 組の番号。
    #[save(5)]
    set: u16,
    /// 組の中の番号。
    #[save(6)]
    index: u16,
    /// 予備の場所の大きさ (見出し・まとまり・ブロック)。
    #[save(7)]
    header_reserve: u16,
    /// まとまりの予備。
    #[save(8)]
    folder_reserve: u8,
    /// ブロックの予備。
    #[save(9)]
    data_reserve: u8,
    /// まとまりの表の位置。
    #[save(10)]
    folder_table: u32,
}

/// 今のファイル。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
struct Entry {
    /// まとまりの中の位置 (書いた分だけ進む)。
    #[save(1)]
    offset: u32,
    /// まだ書いていないバイト数。
    #[save(2)]
    left: u32,
    /// まとまりの番号。
    #[save(3)]
    folder: u16,
    /// 日付。
    #[save(4)]
    date: u16,
    /// 時刻。
    #[save(5)]
    time: u16,
    /// 属性。
    #[save(6)]
    attribs: u16,
    /// 大きさ。
    #[save(7)]
    size: u32,
    /// 書き先 (開いていなければ 0)。
    #[save(8)]
    target: u32,
    /// 直前に書くと頼んだバイト数。
    #[save(9)]
    writing: u32,
}

/// 読んでいるまとまり。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Folder {
    /// 番号。
    #[save(1)]
    number: u16,
    /// 出力の置き場にあるブロックの、まとまりの中の位置。
    #[save(2)]
    start: u32,
    /// そのバイト数。
    #[save(3)]
    len: u32,
    /// 中身の位置。
    #[save(4)]
    data: u32,
    /// 圧縮の種類の欄。
    #[save(5)]
    kind: u16,
}

/// FDICopy の一回の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    #[save(1)]
    order: Order,
    #[save(2)]
    phase: Phase,
    /// 開いた書庫 (開けた順)。
    #[save(3)]
    open: Vec<u32>,
    #[save(4)]
    cabinet: Cabinet,
    /// 表を読む側の位置。
    #[save(5)]
    position: u32,
    /// まだ読んでいない書庫の名前の数。
    #[save(6)]
    names: u8,
    /// まだ読んでいないファイルの数。
    #[save(7)]
    files: u16,
    #[save(8)]
    entry: Entry,
    #[save(9)]
    folder: Option<Folder>,
    /// 読んだブロックの見出し (cbData・cbUncomp・検査の数の順)。
    #[save(10)]
    block: Vec<u8>,
    /// 閉じた後に答える失敗。
    #[save(11)]
    fault: Option<Fault>,
    /// 版の誤りの版。
    #[save(12)]
    version: u32,
    /// LZX のまとまりの展開の状態。
    #[save(13, absent = None)]
    lzx: Option<Lzx>,
    /// 移る途中の次の書庫。
    #[save(14, absent = None)]
    next: Option<spanning::Next>,
    /// 入力の置き場に持つ、切れたブロックの前の部分のバイト数。
    #[save(15, absent = 0)]
    held: u32,
    /// 持っている部分の数。
    #[save(16, absent = 0)]
    pieces: u8,
    /// ファイルの表は後の書庫のもの。
    #[save(17, absent = false)]
    continued: bool,
    /// 次に閉じるファイルは書庫を移ったもので、知らせの psz2 を書かない。
    #[save(18, absent = false)]
    quiet: bool,
    /// 次の書庫を開くパス。呼び出し側が書き換える。
    #[save(19, absent = Vec::new())]
    path: Vec<u8>,
}

impl Job {
    /// 新しい呼び出し。
    #[must_use]
    pub fn new(order: Order) -> Self {
        let path = order.folder_path.clone();
        Self { order, phase: Phase::Start, open: Vec::new(), cabinet: Cabinet::default(), position: 0, names: 0, files: 0, entry: Entry::default(), folder: None, block: Vec::new(), fault: None, version: 0, lzx: None, next: None, held: 0, pieces: 0, continued: false, quiet: false, path }
    }

    /// 前の一手の答えを受けて、次の一手を答える。初めの呼び出しの答えは読まない。
    ///
    /// # 契約
    /// - 後: 終わりを答える前に、開いた書庫と書き先を閉じる @test(every_failure_closes_what_was_opened)
    /// - 変える: self, buffers
    /// - 失敗: 変えうる self, buffers — 答えの `Act` が失敗を持つ
    ///
    /// 篩型で絞らない: 戻り値と読んだバイトはゲストの値で、どの値でも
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

impl Fault {
    /// ERF の erfOper に書く FDIERROR の番号。
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::NotFound => 1,
            Self::NotCabinet => 2,
            Self::Version => 3,
            Self::Corrupt => 4,
            Self::Alloc => 5,
            Self::Compression => 6,
            Self::Decompress => 7,
            Self::Target => 8,
            Self::Reserve => 9,
            Self::WrongCabinet => 10,
            Self::Abort => 11,
        }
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
