//! クラスのオブジェクトとアパートメントの関数が一緒に借りる ole32 の状態と、その関数の、葉の DLL や部品にも及ぶ頼み。

use kome::ThreadId;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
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
}

impl Ask for Errand {
    type Reply = Done;
}
