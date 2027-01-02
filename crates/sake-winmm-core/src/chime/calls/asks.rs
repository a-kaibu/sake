//! `PlaySound` の処理が外へ頼むことと、続き。

use kome::ObjectId;
use sake_host::HostPath;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Ask;
use sake_winfiles::whole::{ReadWhole, Unread};

use super::super::flags::Flags;
use crate::wave::clip::Clip;

/// 処理が外へ頼むこと。
#[derive(Clone, Debug)]
pub enum Wanting {
    /// 鳴っている音を今まで進め、鳴っているかを答える。
    Busy,
    /// 番地の名前の文字列を読む。
    Name {
        /// 番地。
        at: Va,
        /// UTF-16 か。
        wide: bool,
    },
    /// 番地の WAVE を読む。
    Memory(Va),
    /// モジュールの、名前の "WAVE" の資源を読む。
    Resource {
        /// モジュール (0 は実行ファイル)。
        module: u32,
        /// 名前か番号。
        name: Va,
        /// UTF-16 か。
        wide: bool,
    },
    /// 登録の別名の音のファイルの名前を引く (`application` なら実行ファイルの登録を先に)。
    Scheme {
        /// 別名。
        alias: String,
        /// 実行ファイルの登録を先に引く。
        application: bool,
    },
    /// ファイルの名前を、今のディレクトリから解く。
    Resolve(String),
    /// ファイル全体を読む。
    Read(ReadWhole),
    /// 鳴っている音を止める。
    Stop,
    /// 鳴っている音を止めて `clip` を鳴らす。`wait` なら鳴り終わるか止まるときに立つ資源を答える。
    Play {
        /// 音。
        clip: Clip,
        /// 繰り返すか。
        looping: bool,
        /// 呼んだ側が待つか。
        wait: bool,
    },
    /// 資源が立つのを待つ。
    Wait(ObjectId),
}

/// 頼みの答え。
#[derive(Clone, Debug)]
pub enum Told {
    /// 鳴っているか。
    Busy(bool),
    /// 名前の文字列。
    Name(String),
    /// 解いた道筋。
    Path(HostPath),
    /// 読んだ中身。
    Bytes(Result<Vec<u8>, Unread>),
    /// 別名の音のファイルの名前 (登録が無ければ `None`、空なら音なし)。
    Scheme(Option<String>),
    /// 鳴らし始めた。待つなら、その資源。
    Played(Option<ObjectId>),
    /// 止めた、か待ちが解けた。
    Done,
}

impl Ask for Wanting {
    type Reply = Told;
}

/// 持ち越す呼び出し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Call {
    /// 指定。
    pub(super) flags: Flags,
    /// 名前 (番地か番号)。
    pub(super) name: Va,
    /// 資源のモジュール。
    pub(super) module: u32,
    /// 呼んだときに音が鳴っていたか。
    pub(super) sounding: bool,
}

/// 鳴らす音を探している段。
#[derive(Clone, Debug, Save)]
pub enum Search {
    /// 呼ばれた名前の音。
    Named,
    /// 既定の音。`missing` は名前の音が無かったか。
    Default,
}

/// 続き。
#[derive(Clone, Debug, Save)]
pub enum Waiting {
    /// 鳴っているかを聞いた後。
    Busy(Call),
    /// 名前を読んだ後。
    Name(Call),
    /// 別名を引いた後。`name` は呼ばれた名前。
    Scheme(Call, Search, String),
    /// 道筋を解いた後。
    Resolved(Call, Search, String),
    /// ファイルを読んだ後。
    Read(Call, Search, String),
    /// メモリか資源を読んだ後。
    Held(Call),
    /// 止めた後。
    Stopped,
    /// 鳴らし始めた後。
    Played(Call),
    /// 鳴り終わりを待った後。
    Finished,
}
