//! キャビネットを読み進める間の状態。

use sake_save::Save;

/// 手順の今の所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Phase {
    Start,
    Opened,
    Reopened,
    Header,
    ReserveSizes,
    ReserveFreed,
    ReserveAllocated,
    ReserveRead,
    FolderRoom,
    DataRoom,
    Told,
    NameRead,
    NameSkipped,
    TableSought,
    Informed,
    Unlocked,
    ListTold,
    Listed,
    EntryRead,
    EntryTold,
    EntryName,
    EntrySought,
    Asked,
    FolderSought,
    FolderRead,
    DataSought,
    WorkFreed,
    WorkAllocated,
    WorkGivenBack,
    FolderUnlocked,
    BlockHeader,
    BlockData,
    BlockUnlocked,
    Written,
    TargetClosed,
    Closed,
    EndTold,
    Ended,
    Closing,
    Done,
    /// 窓の大きさが扱えないまとまりの置き場を返した。
    WindowGivenBack,
    /// 前の書庫から続くファイルを知らせた。
    PartialTold,
    /// 次の書庫へ移るために書庫を閉じた。
    Leaving,
    /// 次の書庫を知らせた。
    NextTold,
    /// 次の書庫のまとまりの見出しへ動いた。
    NextFolderSought,
    /// その見出しを読んだ。
    NextFolderRead,
    /// 中身の位置へ動いた。
    NextDataSought,
    /// 切れたブロックの後の見出しを読もうとした。
    PastPiece,
}

/// 見出しのうち、手順が使うもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Cabinet {
    /// ファイルの表の位置。
    pub(super) table: u32,
    /// まとまりの数。
    pub(super) folders: u16,
    /// ファイルの数。
    pub(super) files: u16,
    /// 旗。
    pub(super) flags: u16,
    /// 組の番号。
    pub(super) set: u16,
    /// 組の中の番号。
    pub(super) index: u16,
    /// 予備の場所の大きさ (見出し・まとまり・ブロック)。
    pub(super) header_reserve: u16,
    /// まとまりの予備。
    pub(super) folder_reserve: u8,
    /// ブロックの予備。
    pub(super) data_reserve: u8,
    /// まとまりの表の位置。
    pub(super) folder_table: u32,
}

/// 今のファイル。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Entry {
    /// まとまりの中の位置 (書いた分だけ進む)。
    pub(super) offset: u32,
    /// まだ書いていないバイト数。
    pub(super) left: u32,
    /// まとまりの番号。
    pub(super) folder: u16,
    /// 日付。
    pub(super) date: u16,
    /// 時刻。
    pub(super) time: u16,
    /// 属性。
    pub(super) attribs: u16,
    /// 大きさ。
    pub(super) size: u32,
    /// 書き先 (開いていなければ 0)。
    pub(super) target: u32,
    /// 直前に書くと頼んだバイト数。
    pub(super) writing: u32,
}

/// 読んでいるまとまり。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Folder {
    /// 番号。
    pub(super) number: u16,
    /// 出力の置き場にあるブロックの、まとまりの中の位置。
    pub(super) start: u32,
    /// そのバイト数。
    pub(super) len: u32,
    /// 中身の位置。
    pub(super) data: u32,
    /// 圧縮の種類の欄。
    pub(super) kind: u16,
}
