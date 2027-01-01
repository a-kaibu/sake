//! ファイル全体を読む頼み。読む間は土台が呼んだスレッドを待たせ、読み終えたファイルを閉じてから中身を渡す。

use sake_host::HostPath;
use sake_kernel32_core::handles::FileKey;
use sake_save::Save;
use sake_winapi::step::Ask;

/// ファイル全体を読むあいだの、ほかの書き手の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writers {
    /// 書くために開いているものとも並べる (初期化ファイル・ファイルのフォント・実行中に読み込む DLL・動画など。Windows の共有の条件は測っていない)。
    Allowed,
    /// 書くために開いているものとは並べない (ファイルのカーソル、guest/curfile.golden の write_open)。
    Refused,
}

/// 道筋 `path` のファイル全体を読む。答えは中身か、読めない訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadWhole {
    /// 記憶域の道筋。
    pub path: HostPath,
    /// ほかの書き手の扱い。
    pub writers: Writers,
}

impl Ask for ReadWhole {
    type Reply = Result<Vec<u8>, Unread>;
}

/// 開いて表に入れたファイル `file` を `data` だけの中身にして閉じる。中身が空ならすぐ閉じる。済まなければその訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    /// 空にして開いたファイル。
    pub file: FileKey,
    /// 書く中身。
    pub data: Vec<u8>,
}

/// 全体を読むか書く頼み。答えは読んだ中身 (書けば空) か、済まない訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transfer {
    /// 全体を読む。
    Read(ReadWhole),
    /// 全体を書く。
    Store(Store),
}

impl Ask for Transfer {
    type Reply = Result<Vec<u8>, Unread>;
}

/// ファイル全体を読めない訳。Windows で測ったかは、頼む関数ごとに違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Unread {
    /// ファイルが無い。
    Missing,
    /// 空のファイル。
    Empty,
    /// 途中のディレクトリが無い。
    NoDirectory,
    /// 無いの他の理由で開けない (ディレクトリ、アクセスの拒否)。
    Unopenable,
    /// 開いているファイルと共有できないか、範囲に錠がある。
    Shared,
    /// 4 GiB を超える。
    TooLarge,
    /// 読む要求か待ちを作れない。
    NoResources,
    /// 読む要求が失敗したか、読む間に長さが変わった。
    Changed,
}
