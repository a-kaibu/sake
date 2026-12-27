//! キャビネットを読み進める間の状態。

use sake_save::Save;

/// 手順の今の所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Phase {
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
pub(super) struct Cabinet {
    /// ファイルの表の位置。
    #[save(1)]
    pub(super) table: u32,
    /// まとまりの数。
    #[save(2)]
    pub(super) folders: u16,
    /// ファイルの数。
    #[save(3)]
    pub(super) files: u16,
    /// 旗。
    #[save(4)]
    pub(super) flags: u16,
    /// 組の番号。
    #[save(5)]
    pub(super) set: u16,
    /// 組の中の番号。
    #[save(6)]
    pub(super) index: u16,
    /// 予備の場所の大きさ (見出し・まとまり・ブロック)。
    #[save(7)]
    pub(super) header_reserve: u16,
    /// まとまりの予備。
    #[save(8)]
    pub(super) folder_reserve: u8,
    /// ブロックの予備。
    #[save(9)]
    pub(super) data_reserve: u8,
    /// まとまりの表の位置。
    #[save(10)]
    pub(super) folder_table: u32,
}

/// 今のファイル。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Entry {
    /// まとまりの中の位置 (書いた分だけ進む)。
    #[save(1)]
    pub(super) offset: u32,
    /// まだ書いていないバイト数。
    #[save(2)]
    pub(super) left: u32,
    /// まとまりの番号。
    #[save(3)]
    pub(super) folder: u16,
    /// 日付。
    #[save(4)]
    pub(super) date: u16,
    /// 時刻。
    #[save(5)]
    pub(super) time: u16,
    /// 属性。
    #[save(6)]
    pub(super) attribs: u16,
    /// 大きさ。
    #[save(7)]
    pub(super) size: u32,
    /// 書き先 (開いていなければ 0)。
    #[save(8)]
    pub(super) target: u32,
    /// 直前に書くと頼んだバイト数。
    #[save(9)]
    pub(super) writing: u32,
}

/// 読んでいるまとまり。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Folder {
    /// 番号。
    #[save(1)]
    pub(super) number: u16,
    /// 出力の置き場にあるブロックの、まとまりの中の位置。
    #[save(2)]
    pub(super) start: u32,
    /// そのバイト数。
    #[save(3)]
    pub(super) len: u32,
    /// 中身の位置。
    #[save(4)]
    pub(super) data: u32,
    /// 圧縮の種類の欄。
    #[save(5)]
    pub(super) kind: u16,
}
