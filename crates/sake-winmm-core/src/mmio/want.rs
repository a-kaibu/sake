//! mmio の関数の進み方が頼むことと、その答え。

mod call;
pub use self::call::Call;
use sake_save::Save;
use super::MmioCase;
use sake_winapi::error::WinError;

pub use super::open::{First, Opening, Source};
use super::File;

/// 成功。
pub const DONE: u32 = 0;
/// MMSYSERR_INVALFLAG。
pub const INVALID_FLAG: u32 = 10;
/// MMIOERR_FILENOTFOUND。
pub const FILE_NOT_FOUND: u32 = 0x101;
/// MMIOERR_CANNOTCLOSE。
pub const CANNOT_CLOSE: u32 = 0x104;
/// MMIOERR_CANNOTREAD。
pub const CANNOT_READ: u32 = 0x105;
/// MMIOERR_CANNOTWRITE。
pub const CANNOT_WRITE: u32 = 0x106;
/// MMIOERR_CANNOTSEEK。
pub const CANNOT_SEEK: u32 = 0x107;
/// MMIOERR_CANNOTEXPAND。
pub const CANNOT_EXPAND: u32 = 0x108;
/// MMIOERR_CHUNKNOTFOUND。
pub const CHUNK_NOT_FOUND: u32 = 0x109;
/// MMIOERR_UNBUFFERED。
pub const UNBUFFERED: u32 = 0x10A;
/// 塊の終わりが 31 ビットに収まらない mmioAscend の答え (guest/mmiomem.golden の up.back・up.large・up.negative)。
pub const ASCEND_OUT_OF_RANGE: u32 = 0x110;
/// 数を返す関数の失敗。
pub const FAILED: u32 = u32::MAX;

/// mmioFlush の MMIO_EMPTYBUF。
pub const EMPTY_BUFFER: u32 = 0x10;

/// MMIOM_READ の知らせ。
pub const READ: u32 = 0;
/// MMIOM_WRITE の知らせ。
pub const WRITE: u32 = 1;
/// MMIOM_SEEK の知らせ。
pub const SEEK: u32 = 2;
/// MMIOM_OPEN の知らせ。
pub const OPEN: u32 = 3;
/// MMIOM_CLOSE の知らせ。
pub const CLOSE: u32 = 4;
/// MMIOM_WRITEFLUSH の知らせ。
pub const WRITE_FLUSH: u32 = 5;
/// SEEK_SET。
pub const FROM_START: u32 = 0;
/// SEEK_CUR。
pub const FROM_HERE: u32 = 1;
/// SEEK_END。
pub const FROM_END: u32 = 2;

/// ファイルの中身を持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Device {
    /// 入れ物そのもの ('MEM ')。
    Memory,
    /// kernel32 のファイル ('DOS ')。ハンドルは adwInfo の一つ目。
    Disk,
    /// 呼び手の手続き。
    Guest(u32),
}

/// kernel32 に頼むこと。名前を使うものは、開いている関数の名前を渡す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Disk {
    /// CreateFileA。答えはハンドル。
    Open(Opening),
    /// GetFileAttributesA。答えは属性。
    Attributes,
    /// DeleteFileA。答えは BOOL。
    Delete,
    /// GetFullPathNameA で名前の入れ物を書き換える。答えは長さ (0 は失敗)。
    FullName,
    /// ReadFile。答えは BOOL と読んだ数。
    Read {
        /// ハンドル。
        handle: u32,
        /// 読む先。
        to: u32,
        /// 数。
        count: u32,
    },
    /// WriteFile。答えは BOOL と書いた数。
    Write {
        /// ハンドル。
        handle: u32,
        /// 書く元。
        from: Source,
        /// 数。
        count: u32,
    },
    /// SetFilePointer。答えは位置。
    Seek {
        /// ハンドル。
        handle: u32,
        /// 動く量。
        offset: u32,
        /// 元。
        origin: u32,
    },
    /// CloseHandle。答えは BOOL。
    Close {
        /// ハンドル。
        handle: u32,
    },
}

/// 進み方が頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Want {
    /// ゲストのバイトを写す。
    Copy {
        /// 写す先。
        to: u32,
        /// 写す元。
        from: Source,
        /// 数。
        count: u32,
    },
    /// 塊の欄を読む。答えは五つの語。
    Load {
        /// MMCKINFO の番地。
        at: u32,
    },
    /// 一つの語を書く。
    Store {
        /// 番地。
        at: u32,
        /// 値。
        value: u32,
    },
    /// 今の状態を MMIOINFO に書く。
    Tell {
        /// MMIOINFO の番地。
        at: u32,
    },
    /// プロセスのヒープから確保する。答えは番地 (取れなければ 0)。
    Allocate {
        /// 大きさ。
        size: u32,
    },
    /// 確保した入れ物を伸ばす。答えは番地 (取れなければ 0)。
    Resize {
        /// 番地。
        at: u32,
        /// 新しい大きさ。
        size: u32,
    },
    /// 確保した入れ物を放す。
    Free {
        /// 番地。
        at: u32,
    },
    /// 最後のエラーを変える。
    Error(WinError),
    /// 名前のファイルを探し、見つかった完全な名前を以後の名前にする。答えは見つかれば 1。
    Search,
    /// kernel32 に頼む。
    Disk(Disk),
    /// 呼び手の手続きを呼ぶ。答えは手続きの値と、返った後の状態。
    Message {
        /// 手続き。
        procedure: u32,
        /// 知らせ。
        message: u32,
        /// 一つ目の引数。
        first: First,
        /// 二つ目の引数。
        second: u32,
    },
}

/// 頼んだことの答え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Answer {
    /// 語。
    pub words: [u32; 5],
    /// 手続きから返った後の状態。
    pub file: Option<File>,
}

impl Answer {
    /// 一つの語の答え。
    ///
    /// # 契約
    /// - 後: 一つ目の語が `value` で、状態は変えない @kani(winmm_mmio_replay)
    #[must_use]
    pub const fn one(value: u32) -> Answer {
        Answer { words: [value, 0, 0, 0, 0], file: None }
    }

    /// 一つ目の語。
    ///
    /// # 契約
    /// - 後: 一つ目の語 @kani(winmm_mmio_replay)
    #[must_use]
    pub const fn value(&self) -> u32 {
        let [value, ..] = self.words;
        value
    }
}

/// 進み方が先へ行けない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 答えの要ること。
    Want(Want),
    /// 今の状態から同じ関数をやり直す (塊を一つ飛ばした)。
    Again,
    /// 扱わない使い方。
    Refuse(MmioCase),
}

/// 進み方の結果。
pub type Stepped<T> = Result<T, Stop>;
