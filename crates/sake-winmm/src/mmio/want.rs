//! mmio の関数の進み方が頼むことと、その答え。

use sake_save::Save;
use crate::cases::WinmmCase;
use sake::win::error::WinError;

use super::chunk::{Chunk, Find};
use super::file::File;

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

/// 書くバイトの元。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Source {
    /// ゲストの番地から。
    #[save(1)]
    Guest(#[save(1)] u32),
    /// 0 のバイト (塊の詰め物)。
    #[save(2)]
    Zero,
}

/// 名前のファイルの開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Opening {
    /// dwDesiredAccess。
    #[save(1)]
    pub(super) access: u32,
    /// dwShareMode。
    #[save(2)]
    pub(super) share: u32,
    /// 空のファイルを作る (CREATE_ALWAYS)。偽なら在るものを探して開く。
    #[save(3)]
    pub(super) create: bool,
}

impl Opening {
    /// mmioOpen の旗 `flags` の開き方。
    ///
    /// # 契約
    /// - 後: 下の 2 ビットの 0 は読み、1 は書き、他は両方。0x70 の欄の 1 は共有しない、2 は読みだけ、3 は書きだけ、他は両方を許す @kani(winmm_mmio_opening) @test(sake::guests mmioname::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    pub(super) const fn of(flags: u32) -> Opening {
        const GENERIC_READ: u32 = 0x8000_0000;
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const SHARE_READ: u32 = 1;
        const SHARE_WRITE: u32 = 2;
        const CREATE: u32 = 0x1000;
        let access = match flags & 3 {
            0 => GENERIC_READ,
            1 => GENERIC_WRITE,
            _ => GENERIC_READ | GENERIC_WRITE,
        };
        let share = match flags & 0x70 {
            0x10 => 0,
            0x20 => SHARE_READ,
            0x30 => SHARE_WRITE,
            _ => SHARE_READ | SHARE_WRITE,
        };
        Opening { access, share, create: flags & CREATE != 0 }
    }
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

/// 手続きへの知らせの一つ目の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum First {
    /// 値。
    #[save(1)]
    Value(#[save(1)] u32),
    /// 0 のバイトの番地。
    #[save(2)]
    Zero,
    /// 開いている関数の名前。
    #[save(3)]
    Name,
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
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    pub(super) const fn one(value: u32) -> Answer {
        Answer { words: [value, 0, 0, 0, 0], file: None }
    }

    /// 一つ目の語。
    ///
    /// # 契約
    /// - 後: 一つ目の語 @kani(winmm_mmio_replay)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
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

/// mmio の関数一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Operation {
    /// mmioOpen (手続きを決めた後)。
    #[save(1)]
    Open {
        /// 名前があるか。
        #[save(1)]
        named: bool,
    },
    /// mmioClose。
    #[save(2)]
    Close {
        /// 旗。
        #[save(1)]
        flags: u32,
    },
    /// mmioRead。
    #[save(3)]
    Read {
        /// 読む先。
        #[save(1)]
        to: u32,
        /// 数。
        #[save(2)]
        count: u32,
    },
    /// mmioWrite。
    #[save(4)]
    Write {
        /// 書く元。
        #[save(1)]
        from: u32,
        /// 数。
        #[save(2)]
        count: u32,
    },
    /// mmioSeek。
    #[save(5)]
    Seek {
        /// 動く量。
        #[save(1)]
        offset: u32,
        /// 元。
        #[save(2)]
        origin: u32,
    },
    /// mmioFlush。
    #[save(6)]
    Flush {
        /// 旗。
        #[save(1)]
        flags: u32,
    },
    /// mmioSetBuffer。
    #[save(7)]
    SetBuffer {
        /// 新しい入れ物。
        #[save(1)]
        buffer: u32,
        /// 大きさ。
        #[save(2)]
        size: u32,
    },
    /// mmioAdvance。
    #[save(8)]
    Advance {
        /// 呼び手の MMIOINFO の番地と中身。
        #[save(1)]
        given: Option<(u32, File)>,
        /// 旗。
        #[save(2)]
        flags: u32,
    },
    /// mmioDescend。
    #[save(9)]
    Descend {
        /// MMCKINFO の番地。
        #[save(1)]
        at: u32,
        /// 親。
        #[save(2)]
        parent: Option<Chunk>,
        /// 探し方。
        #[save(3)]
        find: Find,
    },
    /// mmioAscend。
    #[save(10)]
    Ascend {
        /// MMCKINFO の番地。
        #[save(1)]
        at: u32,
        /// その中身。
        #[save(2)]
        chunk: Chunk,
    },
    /// mmioCreateChunk。
    #[save(11)]
    CreateChunk {
        /// MMCKINFO の番地。
        #[save(1)]
        at: u32,
        /// 旗。
        #[save(2)]
        flags: u32,
    },
    /// mmioSendMessage。
    #[save(12)]
    Send {
        /// 知らせ。
        #[save(1)]
        message: u32,
        /// 一つ目の引数。
        #[save(2)]
        first: u32,
        /// 二つ目の引数。
        #[save(3)]
        second: u32,
    },
}

impl Operation {
    /// 関数の名前 (mmioOpen は ANSI の名前を渡すもの)。
    pub(super) const fn api(self) -> &'static str {
        match self {
            Operation::Open { .. } => "mmioOpenA",
            Operation::Close { .. } => "mmioClose",
            Operation::Read { .. } => "mmioRead",
            Operation::Write { .. } => "mmioWrite",
            Operation::Seek { .. } => "mmioSeek",
            Operation::Flush { .. } => "mmioFlush",
            Operation::SetBuffer { .. } => "mmioSetBuffer",
            Operation::Advance { .. } => "mmioAdvance",
            Operation::Descend { .. } => "mmioDescend",
            Operation::Ascend { .. } => "mmioAscend",
            Operation::CreateChunk { .. } => "mmioCreateChunk",
            Operation::Send { .. } => "mmioSendMessage",
        }
    }
}

/// 書く元 `from` の `by` バイト先。
///
/// # 契約
/// - 後: 番地は `by` だけ先、0 のバイトはそのまま @kani(winmm_mmio_spans)
///
/// 篩型で絞らない: 数はどの値でも (回る足し算だけ)
pub(super) const fn advanced(from: Source, by: u32) -> Source {
    match from {
        Source::Guest(at) => Source::Guest(at.wrapping_add(by)),
        Source::Zero => Source::Zero,
    }
}

/// 書く元 `from` の `by` バイト先を、手続きの一つ目の引数にする。
///
/// # 契約
/// - 後: 番地は値、0 のバイトは 0 のバイトの番地 @kani(winmm_mmio_spans)
///
/// 篩型で絞らない: 数はどの値でも (回る足し算だけ)
pub(super) const fn source_from(from: Source, by: u32) -> First {
    match advanced(from, by) {
        Source::Guest(at) => First::Value(at),
        Source::Zero => First::Zero,
    }
}
