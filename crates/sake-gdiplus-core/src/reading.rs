//! ファイルを読む関数の頼み。名前を読んで開き、全体を読み終えるまで待つのは、頼みを運ぶ側。

use sake_kernel32_core::handles::FileKey;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Ask;

/// ファイルを読む関数の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 番地 `name` の名前のファイルを開いて、全体を読む。読み始められたら `clear` (0 でなければ) に NULL を書く。
    Open {
        /// UTF-16 の名前。
        name: Va,
        /// ほかの書き手を許すか。
        writers: bool,
        /// NULL を書く出力先。
        clear: Va,
    },
    /// 読み終えた要求を終え、ファイル `0` は開いておく。
    Keep(FileKey),
    /// ファイル `file` を `read` バイト読んだとして閉じる。
    Finish {
        /// ファイル。
        file: FileKey,
        /// 読んだバイト数。
        read: u64,
    },
    /// 0 で埋めたヒープのブロックを取る。取れなければ `None`。
    Block(u32),
}

/// 開けなかった訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// 名前を道筋にできず、ゲストへ返すエラー。
    Name(WinError),
    /// ファイルが無い。
    Missing,
    /// 中身が空。
    Empty,
    /// 途中のディレクトリが無い。
    NoDirectory,
    /// ほかの開き手と共有できない。
    Shared,
    /// 開けない。
    Unopenable,
    /// 大きすぎる。
    TooLarge,
    /// 読み込みを出せない。
    NoResources,
}

/// [`Wanted`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Got {
    /// 開けなかった。
    Failed(Failure),
    /// 全体を読んだ。ファイルは開いたまま。
    Read {
        /// ファイル。
        file: FileKey,
        /// 中身。
        data: Vec<u8>,
    },
    /// ファイルを閉じたか、要求を終えた。
    Done,
    /// 取ったブロック。
    Block(Option<u32>),
}

impl Ask for Wanted {
    type Reply = Got;
}
