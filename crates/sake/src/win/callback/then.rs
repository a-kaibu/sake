//! ゲストの関数から戻った後の、続きの印。

use super::*;

/// 手続きが戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 手続きの結果を関数の結果にする。
    Result,
    /// 手続きの結果に関わらず、この値を関数の結果にする。
    Value(u32),
    /// UnhandledExceptionFilter の呼んだ未処理の例外の関数の答え ([`crate::win::kernel32::exception`])。
    Unhandled,
    /// 同じ手続きへの決まった呼び出しの列の続き ([`crate::win::series`])。
    Calls(Box<crate::win::series::Calls>),
    /// ゲストのオブジェクトの方法の決まった呼び出しの列の続き ([`crate::win::series`])。
    Methods(Box<crate::win::series::Methods>),
    /// DLL の書いた続き ([`crate::win::leaf::call`])。
    Leaf(crate::win::leaf::Resume),
    /// 純粋な crate に書いた関数の続き ([`crate::win::step`])。
    Step(crate::win::step::Called),
    /// [`Then::Leaf`] と同じだが、手続きは float を ST(0) で返し、続きにはその単精度のビットを結果として渡す。
    LeafSingle(crate::win::leaf::Resume),
    /// 葉の DLL の裏のスレッドの手続きの続き ([`crate::win::leaf::Hooks::serve`])。
    Service,
    /// SetErrorInfo・GetErrorInfo が情報の関数を呼んだ続き ([`crate::win::leaf::OleSteps`])。
    ErrorInfo(crate::win::ole32::errinfo::Step),
    /// クラスのオブジェクトの関数を呼んだ続き ([`crate::win::leaf::OleSteps`])。
    ClassObject(crate::win::ole32::classobj::Step),
    /// CoMarshalInterface と取り出しがオブジェクトの関数を呼んだ続き ([`crate::win::leaf::OleSteps`])。
    Marshal(Box<crate::win::ole32::marshal::Step>),
    /// 積まれた手続き (APC) の続き (次の手続きか、呼び終えた後の答え)。
    Apcs(crate::win::kernel32::apc::Delivered),
    /// CopyFileEx の進みの手続きの戻り ([`crate::win::kernel32::copyex`])。
    CopyProgress(Box<crate::win::kernel32::copyex::Job>),
    /// DLL の初期化の関数と TLS の関数 ([`Windows::notices`]) の、`next` 番目からを呼ぶ。
    Notify {
        /// 関数に渡す理由。
        reason: crate::win::TlsReason,
        /// 次に呼ぶ関数の番号。
        next: u32,
        /// 呼び終えた後。
        after: After,
    },
    /// 実行中に読み込むか放すゲストの DLL の DllMain の戻り ([`crate::win::kernel32::dynamic`])。
    Library,
    /// FLS の後始末の関数を順に呼ぶ ([`crate::win::kernel32::fls`])。
    Fls {
        /// 残りの関数と値。
        pending: Vec<FlsCleanup>,
        /// 呼び終えた後。
        done: FlsDone,
    },
}

/// 続き一つの大きさの上限 (バイト)。手続きを呼ぶたびに続きを一つ積むので、一つの腕の欄が増えると全ての呼び出しの確保が増える
/// (今の最も大きいものに合わせる)。これより大きい続きは箱に入れる。
pub(super) const THEN_BYTES: usize = 40;

impl Then {
    /// 呼び返しの中の例外を、呼んだ関数が受け止めるか ([`crate::win::kernel32::seh`])。
    pub(super) const fn guards(&self) -> bool {
        match self {
            Then::Calls(calls) => calls.guarded(),
            Then::Result
            | Then::Value(_)
            | Then::Unhandled
            | Then::Methods(_)
            | Then::Leaf(_)
            | Then::Step(_)
            | Then::LeafSingle(_)
            | Then::Service
            | Then::ErrorInfo(_)
            | Then::ClassObject(_)
            | Then::Marshal(_)
            | Then::Apcs(_)
            | Then::CopyProgress(_)
            | Then::Notify { .. }
            | Then::Library
            | Then::Fls { .. } => false,
        }
    }
}
