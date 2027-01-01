//! メモリの呼び出しの引数と、答えにならない失敗。

use kome::Instant;
use sake_linux_core::maps::Tracked;
use sake_process::abort::Abort;

use crate::end::{Case, End, Signal};
use crate::errno::Errno;
use super::{MAP_ANONYMOUS, MAP_PRIVATE, MAP_SHARED, MAP_TYPE};

/// mmap の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileMap {
    /// 望む番地。
    pub at: u64,
    /// 長さ。
    pub len: u64,
    /// 権限。
    pub bits: u32,
    /// 旗。
    pub flags: u32,
    /// 記述子。
    pub descriptor: u32,
    /// ファイルの中の位置 (バイト)。
    pub offset: u64,
}

/// 頼まれた対応づけの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    /// ファイルの内容を写した、自分だけのページ。
    PrivateFile,
    /// ファイルの内容を映す、分け合うページ。
    SharedFile,
    /// 他 (無名のもの、分け合うもの)。
    Other,
}

impl FileMap {
    /// 記述子を使わない指定か。
    #[must_use]
    pub(crate) const fn anonymous(self) -> bool {
        self.flags & MAP_ANONYMOUS != 0
    }

    /// 対応づけの種類。
    ///
    /// # 契約
    /// - 後: 無名の指定が無ければ、`MAP_PRIVATE` は [`Mapping::PrivateFile`]、`MAP_SHARED` は [`Mapping::SharedFile`] @test(file_mappings_match_linux)
    #[must_use]
    pub(crate) const fn mapping(self) -> Mapping {
        if self.flags & MAP_ANONYMOUS != 0 {
            return Mapping::Other;
        }
        match self.flags & MAP_TYPE {
            MAP_PRIVATE => Mapping::PrivateFile,
            MAP_SHARED => Mapping::SharedFile,
            _ => Mapping::Other,
        }
    }
}

/// 対応づけるファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// ファイルの層が覚えた番号。
    pub file: u32,
    /// 後の変更を映すなら、その様子。
    pub shown: Option<Tracked>,
}

/// 対応づけを頼まれた記述子の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// 読める端 (標準入力)。
    Read,
    /// 書ける端 (標準出力と標準エラー)。
    Write,
    /// ディレクトリか、ゲストの作ったパイプなど、普通のファイルでも装置でもないもの。
    File,
    /// 数を数える口。内容を持たず、どう開いていても対応づけられない。
    Counter,
    /// 普通のファイル。
    Regular {
        /// 読めるように開いたか。
        reads: bool,
    },
    /// 装置 (`/dev` の下)。`zero` なら、無名の対応づけと同じものになる。
    Device {
        /// `/dev/zero` か。
        zero: bool,
        /// 読めるように開いたか。
        reads: bool,
        /// 書けるように開いたか。
        writes: bool,
        /// 始めの位置が 0 でないか。
        shifted: bool,
    },
}

/// ゲストへ返る失敗か、実行を止める理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// ゲストへ返る。
    Errno(Errno),
    /// 扱わない使い方。
    Unsupported(Case),
    /// 実行を止める。
    End(End),
    /// システムコールの送ったシグナルで終わる。
    Killed(Signal),
    /// 他のプロセスが進むまで、システムコールは終わらない。
    Waits(Waits),
}

/// 途中で待つシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waits {
    /// どのプロセスも進めず、時刻も入力も待たないときに、実行を止める扱わない使い方。
    pub case: Case,
    /// 待つ前に写し終えた長さ。続きはここから。
    pub done: u64,
    /// この時刻になれば、呼び出しは終わる。
    pub until: Option<Instant>,
    /// 標準入力に届くのを待っている。
    pub input: bool,
    /// 名前つきパイプの相手を待っている `open` の、開き終えた記述子。
    pub opened: Option<i32>,
    /// 端末の読みを待ち始めたときに届いていた長さ (`VTIME` の字と字の間の時間は、増えるたびに測り直す)。
    pub queued: usize,
}

impl From<Errno> for Failure {
    fn from(error: Errno) -> Failure {
        Failure::Errno(error)
    }
}

impl From<Abort> for Failure {
    fn from(abort: Abort) -> Failure {
        Failure::End(End::from(abort))
    }
}

impl From<End> for Failure {
    fn from(end: End) -> Failure {
        Failure::End(end)
    }
}
