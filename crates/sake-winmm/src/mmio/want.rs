//! mmio の関数の進み方が頼むことと、その答え。

mod operation;
pub(super) use self::operation::{Operation};
use sake_save::Save;
use crate::cases::WinmmCase;
use sake::win::error::WinError;

pub(super) use sake_winmm_core::mmio::open::{First, Opening, Source};
use sake_winmm_core::mmio::File;

/// mmio の関数の答え。
pub(super) const DONE: u32 = 0;
pub(super) const INVALID_FLAG: u32 = 10;
pub(super) const FILE_NOT_FOUND: u32 = 0x101;
pub(super) const CANNOT_CLOSE: u32 = 0x104;
pub(super) const CANNOT_READ: u32 = 0x105;
pub(super) const CANNOT_WRITE: u32 = 0x106;
pub(super) const CANNOT_SEEK: u32 = 0x107;
pub(super) const CANNOT_EXPAND: u32 = 0x108;
pub(super) const CHUNK_NOT_FOUND: u32 = 0x109;
pub(super) const UNBUFFERED: u32 = 0x10A;
/// 塊の終わりが 31 ビットに収まらない mmioAscend の答え (guest/mmiomem.golden の up.back・up.large・up.negative)。
pub(super) const ASCEND_OUT_OF_RANGE: u32 = 0x110;
/// 数を返す関数の失敗。
pub(super) const FAILED: u32 = u32::MAX;

/// mmioFlush の MMIO_EMPTYBUF。
pub(super) const EMPTY_BUFFER: u32 = 0x10;

/// 手続きへの知らせ: MMIOM_READ・MMIOM_WRITE・MMIOM_SEEK・MMIOM_OPEN・MMIOM_CLOSE・MMIOM_WRITEFLUSH。
pub(super) const READ: u32 = 0;
pub(super) const WRITE: u32 = 1;
pub(super) const SEEK: u32 = 2;
pub(super) const OPEN: u32 = 3;
pub(super) const CLOSE: u32 = 4;
pub(super) const WRITE_FLUSH: u32 = 5;
/// 位置の元: SEEK_SET・SEEK_CUR・SEEK_END。
pub(super) const FROM_START: u32 = 0;
pub(super) const FROM_HERE: u32 = 1;
pub(super) const FROM_END: u32 = 2;

/// ファイルの中身を持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Device {
    /// 入れ物そのもの ('MEM ')。
    #[save(1)]
    Memory,
    /// kernel32 のファイル ('DOS ')。ハンドルは adwInfo の一つ目。
    #[save(2)]
    Disk,
    /// 呼び手の手続き。
    #[save(3)]
    Guest(#[save(1)] u32),
}

/// kernel32 に頼むこと。名前を使うものは、開いている関数の名前を渡す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Disk {
    /// CreateFileA。答えはハンドル。
    #[save(1)]
    Open(#[save(1)] Opening),
    /// GetFileAttributesA。答えは属性。
    #[save(2)]
    Attributes,
    /// DeleteFileA。答えは BOOL。
    #[save(3)]
    Delete,
    /// GetFullPathNameA で名前の入れ物を書き換える。答えは長さ (0 は失敗)。
    #[save(4)]
    FullName,
    /// ReadFile。答えは BOOL と読んだ数。
    #[save(5)]
    Read {
        /// ハンドル。
        #[save(1)]
        handle: u32,
        /// 読む先。
        #[save(2)]
        to: u32,
        /// 数。
        #[save(3)]
        count: u32,
    },
    /// WriteFile。答えは BOOL と書いた数。
    #[save(6)]
    Write {
        /// ハンドル。
        #[save(1)]
        handle: u32,
        /// 書く元。
        #[save(2)]
        from: Source,
        /// 数。
        #[save(3)]
        count: u32,
    },
    /// SetFilePointer。答えは位置。
    #[save(7)]
    Seek {
        /// ハンドル。
        #[save(1)]
        handle: u32,
        /// 動く量。
        #[save(2)]
        offset: u32,
        /// 元。
        #[save(3)]
        origin: u32,
    },
    /// CloseHandle。答えは BOOL。
    #[save(8)]
    Close {
        /// ハンドル。
        #[save(1)]
        handle: u32,
    },
}

/// 進み方が頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Want {
    /// ゲストのバイトを写す。
    #[save(1)]
    Copy {
        /// 写す先。
        #[save(1)]
        to: u32,
        /// 写す元。
        #[save(2)]
        from: Source,
        /// 数。
        #[save(3)]
        count: u32,
    },
    /// 塊の欄を読む。答えは五つの語。
    #[save(2)]
    Load {
        /// MMCKINFO の番地。
        #[save(1)]
        at: u32,
    },
    /// 一つの語を書く。
    #[save(3)]
    Store {
        /// 番地。
        #[save(1)]
        at: u32,
        /// 値。
        #[save(2)]
        value: u32,
    },
    /// 今の状態を MMIOINFO に書く。
    #[save(4)]
    Tell {
        /// MMIOINFO の番地。
        #[save(1)]
        at: u32,
    },
    /// プロセスのヒープから確保する。答えは番地 (取れなければ 0)。
    #[save(5)]
    Allocate {
        /// 大きさ。
        #[save(1)]
        size: u32,
    },
    /// 確保した入れ物を伸ばす。答えは番地 (取れなければ 0)。
    #[save(6)]
    Resize {
        /// 番地。
        #[save(1)]
        at: u32,
        /// 新しい大きさ。
        #[save(2)]
        size: u32,
    },
    /// 確保した入れ物を放す。
    #[save(7)]
    Free {
        /// 番地。
        #[save(1)]
        at: u32,
    },
    /// 最後のエラーを変える。
    #[save(8)]
    Error(#[save(1)] WinError),
    /// 名前のファイルを探し、見つかった完全な名前を以後の名前にする。答えは見つかれば 1。
    #[save(9)]
    Search,
    /// kernel32 に頼む。
    #[save(10)]
    Disk(#[save(1)] Disk),
    /// 呼び手の手続きを呼ぶ。答えは手続きの値と、返った後の状態。
    #[save(11)]
    Message {
        /// 手続き。
        #[save(1)]
        procedure: u32,
        /// 知らせ。
        #[save(2)]
        message: u32,
        /// 一つ目の引数。
        #[save(3)]
        first: First,
        /// 二つ目の引数。
        #[save(4)]
        second: u32,
    },
}

/// 頼んだことの答え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Answer {
    /// 語。
    #[save(1)]
    pub(super) words: [u32; 5],
    /// 手続きから返った後の状態。
    #[save(2)]
    pub(super) file: Option<File>,
}

impl Answer {
    /// 一つの語の答え。
    ///
    /// # 契約
    /// - 後: 一つ目の語が `value` で、状態は変えない @kani(winmm_mmio_replay)
    pub(super) const fn one(value: u32) -> Answer {
        Answer { words: [value, 0, 0, 0, 0], file: None }
    }

    /// 一つ目の語。
    ///
    /// # 契約
    /// - 後: 一つ目の語 @kani(winmm_mmio_replay)
    pub(super) const fn value(&self) -> u32 {
        let [value, ..] = self.words;
        value
    }
}

/// 進み方が先へ行けない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// 答えの要ること。
    Want(Want),
    /// 今の状態から同じ関数をやり直す (塊を一つ飛ばした)。
    Again,
    /// 扱わない使い方。
    Refuse(WinmmCase),
}

/// 進み方の結果。
pub(super) type Step<T> = Result<T, Stop>;
