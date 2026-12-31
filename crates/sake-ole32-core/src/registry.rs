//! クラスのオブジェクトとアパートメントの関数が一緒に借りる ole32 の状態と、その関数の、葉の DLL や部品にも及ぶ頼み。

use kome::ThreadId;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Slot};
use sake_winapi::step::{Ask, Halt};
use sake_winapi::word::Word;

use crate::activate::{Aggregation, Maker, Part};
use crate::classobj::Classes;
use crate::coinit::Com;
use crate::coinit::calls::Companions;
use crate::dragdrop::Endpoints;
use crate::errinfo::Errors;
use crate::guid::Clsid;
use crate::marshal::Marshals;
use crate::request::{Request, Told};
use crate::security::Security;

#[cfg(test)]
pub(crate) mod world;

/// 葉の DLL の作れるクラスの一覧。
pub trait Catalog {
    /// 葉の DLL のクラス `class` の、集約の扱い。どの葉の DLL も持たないクラスは `None`。
    fn aggregation(&self, class: &Clsid) -> Option<Aggregation>;
}

/// ole32 の作った流れの一覧。
pub trait Streams {
    /// `stream` が ole32 の作った、消えていない流れか。
    fn owns(&self, stream: Va) -> bool;
}

/// 呼んだスレッドから見える ole32 の状態。
pub struct Registry<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// プログラムの番地の幅。
    pub word: Word,
    /// スレッドごとの初期化の回数。
    pub com: &'a mut Com,
    /// スレッドごとのエラーの情報。
    pub errors: &'a mut Errors,
    /// 登録したクラスのオブジェクト。
    pub classes: &'a mut Classes,
    /// 受け渡しの参照の控え。
    pub marshals: &'a mut Marshals,
    /// ドラッグして落とす先の登録。
    pub drops: &'a mut Endpoints,
    /// CoInitializeSecurity の状態。
    pub security: &'a mut Security,
    /// 読み込まれる DLL の覚え。
    pub companions: &'a mut dyn Companions,
    /// 葉の DLL のクラス。
    pub catalog: &'a dyn Catalog,
    /// ole32 の流れ。
    pub streams: &'a dyn Streams,
    /// WMI のオブジェクトが一つも残っていないか。
    pub wmi_idle: bool,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

impl Registry<'_> {
    /// オブジェクト `object` の表の `slot` 番目を `rest` で呼ぶ頼み。
    pub(crate) fn method(&mut self, object: u32, slot: Slot, rest: Vec<Argument>) -> Result<Request, Halt> {
        Ok(Request::Call(Invoke::method(&mut self.guest, (ComObject(object), self.word), slot, rest)?))
    }

    /// オブジェクト `object` に口 `iid` を尋ねる頼み。IID と書き戻し先は呼ぶ側の場所で渡し、戻った 2 番目の中身が口。
    pub(crate) fn query(&mut self, object: u32, iid: Clsid) -> Result<Request, Halt> {
        self.method(object, Slot::QUERY_INTERFACE, vec![Argument::Block(iid.to_vec()), Argument::Block(vec![0; if self.word == Word::Wide { 8 } else { 4 }])])
    }
}

/// 葉の DLL や部品にも及ぶ頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errand {
    /// どの DLL の行からも運べる頼み。
    Plain(Request),
    /// スレッドのアパートメントが終わったので、載せたサーバを降ろす。
    Unload {
        /// プロセスの最後のアパートメントか (葉の DLL へ知らせる)。
        last: bool,
        /// WMI のオブジェクトも残っていないか。
        alone: bool,
    },
    /// 作り手 `maker` に、IID `iid` の口を持つ新しい物を作らせる。
    Make {
        /// 作り手。
        maker: Maker,
        /// 求める口。
        iid: Clsid,
    },
    /// ゲストの中で動く部品の、物を作る関数の番地を引く (読み込んでいなければ先に置く)。
    Load(Part),
    /// ole32 の流れに触れる。
    Stream(StreamAsk),
}

/// ole32 の流れへの頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamAsk {
    /// 空の流れを、最後の参照が消えるとブロックも放す形で作る。
    Open,
    /// 位置へ書き、位置を進める。
    Write {
        /// 流れ。
        stream: Va,
        /// 書くバイト。
        bytes: Vec<u8>,
    },
    /// 位置から `count` バイトまでを読み、位置を進める。
    Read {
        /// 流れ。
        stream: Va,
        /// 読むバイト数。
        count: u32,
    },
    /// 位置を始まりへ戻す。
    Rewind(Va),
    /// 参照を一つ放す。
    Release(Va),
}

/// [`StreamAsk`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamTold {
    /// 作った流れ。
    Opened(Va),
    /// 読んだバイト。
    Read(Vec<u8>),
    /// 書いたか、戻したか、放した。
    Finished,
}

/// [`Errand`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// [`Errand::Plain`] の済み方。
    Plain(Told),
    /// サーバを降ろした。oleaut32 がまだ読み込まれているか。
    Unloaded {
        /// oleaut32 が読み込まれているか。
        automation: bool,
    },
    /// 作った物のポインタ。答えない口なら `None`。
    Made(Option<u32>),
    /// 関数の番地。
    Loaded(u32),
    /// [`Errand::Stream`] の済み方。
    Stream(StreamTold),
}

impl Ask for Errand {
    type Reply = Done;
}
