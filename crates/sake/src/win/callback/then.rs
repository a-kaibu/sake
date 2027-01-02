//! ゲストの関数から戻った後の、続きの印。

use super::*;

/// 手続きが戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 手続きの結果を関数の結果にする。
    Result,
    /// 手続きの結果に関わらず、この値を関数の結果にする。
    Value(u32),
    /// 同じ手続きへの決まった呼び出しの列の続き ([`crate::win::series`])。
    Calls(Box<crate::win::series::Calls>),
    /// ゲストのオブジェクトの方法の決まった呼び出しの列の続き ([`crate::win::series`])。
    Methods(Box<crate::win::series::Methods>),
    /// DLL の書いた続き ([`crate::win::leaf::call`])。
    Leaf(crate::win::leaf::Resume),
    /// 純粋な crate に書いた関数の続き ([`crate::win::step`])。
    Step(crate::win::step::Called),
    /// [`Then::Step`] と同じだが、手続きは float を ST(0) で返し、続きにはその単精度のビットを結果として渡す。
    StepSingle(crate::win::step::Called),
    /// [`Then::Leaf`] と同じだが、手続きは float を ST(0) で返し、続きにはその単精度のビットを結果として渡す。
    LeafSingle(crate::win::leaf::Resume),
    /// 葉の DLL の裏のスレッドの手続きの続き ([`crate::win::leaf::Hooks::serve`])。
    Service,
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
    /// 見張りに引数を見せてから手続きを呼ぶ。呼び出しの記録には [`Observed::leave`] と [`Observed::then`] に解いて積む。
    Observed(Box<Observed>),
    /// FLS の後始末の関数を順に呼ぶ ([`crate::win::kernel32::fls`])。
    Fls {
        /// 残りの関数と値。
        pending: sake_kernel32_core::thread::fls::freeing::Pending,
        /// 呼び終えた後。
        ending: Ending,
    },
}

/// 手続きを呼ぶ前に、その引数を見張りの関数に見せる呼び出し (WH_CALLWNDPROC)。
///
/// 見張りは `(0, 0, 引数を後ろから並べた構造体の番地)` で呼ぶ。手続きの引数が指す中身は、見張りと手続きで同じ番地にある。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Observed {
    /// 見張りの関数の番地。
    pub observer: u32,
    /// 見張りが戻った後の続き ([`crate::win::Reply::Return`] を返せば手続きを呼ぶ)。
    pub leave: Then,
    /// 手続きが戻った後の続き。
    pub then: Then,
}

/// 続き一つの大きさの上限 (バイト)。手続きを呼ぶたびに続きを一つ積むので、一つの腕の欄が増えると全ての呼び出しの確保が増える
/// (今の最も大きいものに合わせる)。これより大きい続きは箱に入れる。
pub(super) const THEN_BYTES: usize = 40;

impl Then {
    /// 呼び返しの中の例外を、呼んだ関数が受け止めるか ([`crate::win::kernel32::seh`])。
    pub(super) const fn guards(&self) -> bool {
        match self {
            Then::Calls(calls) => calls.guarded(),
            Then::Observed(observed) => observed.then.guards(),
            Then::Result
            | Then::Value(_)
            | Then::Methods(_)
            | Then::Leaf(_)
            | Then::Step(_)
            | Then::StepSingle(_)
            | Then::LeafSingle(_)
            | Then::Service
            | Then::Apcs(_)
            | Then::CopyProgress(_)
            | Then::Notify { .. }
            | Then::Fls { .. } => false,
        }
    }
}
