//! [`super`] の頼みと続きの値。

use kome::ObjectId;
use sake_host::{FoldedPath, HostPath};
use sake_winapi::encoding::Encoding;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask};
use sake_winapi::wait::Woken;
use sake_winfiles::whole::{ReadWhole, Unread};

use crate::effect::Effects;
use crate::movie::device::Stage;
use crate::wave::decks::Waited;
use crate::words::Order;

/// WAVE のファイルを読む先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    /// 記憶域の道筋。
    pub path: HostPath,
    /// 完全な名前。
    pub full: String,
}

/// 命令の関数の外へ頼むこと。
#[derive(Debug)]
pub enum MciAsk {
    /// 番地の文字列を読む。読めなければ呼んだ位置の例外になり、続きは呼ばれない。
    Text {
        /// 番地。
        at: u32,
        /// 文字の形。
        chars: Encoding,
    },
    /// ファイルの名前を、今のディレクトリから解く。
    WaveFile(String),
    /// 番地の動画のファイルの名前を読んで解く。読めなければ呼んだ位置の例外になる。
    MoviePath(u32),
    /// ファイル全体を読む。
    Read(ReadWhole),
    /// する事を順に済ませる。
    Effects(Effects),
    /// 再生の終わりを待つ、立っていない印を作る。
    NewSignal,
    /// 印を下ろす。
    Reset(ObjectId),
    /// 印が立つまで待つ。
    Wait(ObjectId),
    /// 映すウィンドウを見せる。関数の答えもこれが決め、続きは呼ばれない。
    Show(Hwnd),
    /// 映していたウィンドウを戻す。続きは呼ばれない。
    Close(Stage),
    /// 映すウィンドウを決める。続きは呼ばれない。
    Aim(Hwnd),
}

/// [`MciAsk`] の答え。
#[derive(Debug)]
pub enum MciReply {
    /// 読んだ文字列。
    Text(String),
    /// 解いた WAVE のファイル。
    WaveFile(Located),
    /// 解いた動画のファイル。
    MoviePath(HostPath),
    /// 読んだファイル。
    Read(Result<Vec<u8>, Unread>),
    /// 答えの無い頼みが済んだ。
    Done,
    /// 作った印。
    Signal(ObjectId),
    /// 待ちの解け方。
    Woken(Woken),
}

impl Ask for MciAsk {
    type Reply = MciReply;
}

/// 文字列の命令の呼び出し元の、答えを書く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Talk {
    /// 関数の文字の形。
    pub chars: Encoding,
    /// 答えを書く所。
    pub at: Va,
    /// 答えを書く所の文字数。
    pub size: u32,
    /// 最後のエラーを変えない (鳴らすために開いた装置)。
    pub silent: bool,
}

/// WAVE の装置を開いた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 構造体の欄に装置の番号を書く。
    Number {
        /// 欄の番地。
        at: Va,
    },
    /// 装置の番号を文字列で答える。
    Text(Talk),
    /// ファイルの名前への命令: 命令をして閉じる。
    Once {
        /// 答えを書く所。
        talk: Talk,
        /// 命令。
        order: Order,
        /// 終わりを待つ。
        wait: bool,
    },
}

/// する事を済ませた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 答える。
    Answer(Answer),
    /// 装置の再生の終わりを待つ。
    Wait {
        /// 装置の番号。
        id: u32,
        /// 待った後にすること。
        then: Waited,
    },
    /// 映すウィンドウを見せる。
    Show(Hwnd),
    /// 映していたウィンドウを戻す。
    Close(Stage),
    /// 映すウィンドウを決める。
    Aim(Hwnd),
}

/// 構造体の MCI_OPEN で、まだ読んでいないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OpenCall {
    /// 装置の番号を書く欄の番地。
    pub answer: Va,
    /// lpstrElementName。
    pub element: u32,
    /// lpstrAlias。
    pub alias: u32,
    /// 旗。
    pub flags: u32,
    /// 関数の文字の形。
    pub chars: Encoding,
}

/// 頼みの後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// MCI_OPEN の装置の種類の名前を読んだ。
    Kind(OpenCall),
    /// MCI_OPEN のファイルの名前を読んだ。
    File(OpenCall, Option<String>),
    /// MCI_OPEN の別名を読んだ。
    Alias(OpenCall, String),
    /// 文字列の命令を読んだ。
    Command {
        /// 答えを書く所。
        talk: Talk,
        /// hwndCallback。
        callback: Hwnd,
    },
    /// WAVE のファイルの名前を解いた。
    Resolved {
        /// 装置の名前。
        name: String,
        /// 開いた後にすること。
        after: After,
    },
    /// WAVE のファイルを読んだ。
    Loading {
        /// 装置の名前。
        name: String,
        /// ファイルの完全な名前。
        full: String,
        /// 開いた後にすること。
        after: After,
    },
    /// 動画のファイルの名前を読んだ。
    MovieNamed {
        /// 装置の番号を書く欄の番地。
        answer: Va,
    },
    /// 動画のファイルを読んだ。
    MovieLoading {
        /// 装置の番号。
        id: u32,
        /// ファイルの道筋。
        path: FoldedPath,
        /// 装置の番号を書く欄の番地。
        answer: Va,
    },
    /// する事を済ませた。
    Then(Then),
    /// 再生の終わりを待つ印を作った。
    Signalled {
        /// 装置の番号。
        id: u32,
        /// 待った後にすること。
        then: Waited,
    },
    /// 印を下ろした。
    Lowered {
        /// 印。
        signal: ObjectId,
        /// 待った後にすること。
        then: Waited,
    },
    /// 待ちが解けた。
    Woken(Waited),
    /// 呼ばれない続き。
    Never,
}
