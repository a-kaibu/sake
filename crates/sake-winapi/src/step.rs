//! 処理の関数の答えと、関数の中で済まないことを頼む一手。
//!
//! 一度で済む関数は `fn(状態, 引数) -> Result<Answer, Halt>` と書く。ゲストの手続きを呼ぶ・待つなどで途中で止まる関数は [`Operation`] を実装し、
//! 頼みと続きの値を [`Step::Ask`] で返す。続きは保存できる値で、頼みが済むと答えと一緒に [`Operation::resume`] へ渡る。
//!
//! 状態は一手ごとに借り直す。手続きは何でも変えられるので、手をまたいで持ち越すのは続きに書いた値だけである。

use sake_core::host::StorageError;
use sake_core::end::{Broken, Case};
use sake_isa::MemFault;
use sake_save::Save;

use crate::error::WinError;
use crate::portable::PortableArgs;

#[cfg(test)]
mod tests;

/// 関数の答え: 戻り値と、変えるなら最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Answer {
    /// 戻り値 (64 ビットの値は下の 32 ビット)。
    pub value: u32,
    /// 最後のエラー (変えなければ `None`)。
    pub error: Option<WinError>,
    /// 64 ビットの戻り値の上の 32 ビット (32 ビットの呼び出しでは EDX)。32 ビットの戻り値の関数は `None`。
    pub upper: Option<u32>,
    /// `value` が単精度の小数の語で、ST(0) で返すか。
    pub single: bool,
}

impl Answer {
    /// 最後のエラーを変えずに `value` を返す。
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self { value, error: None, upper: None, single: false }
    }

    /// 最後のエラーを `error` にして `value` を返す。
    #[must_use]
    pub const fn fail(error: WinError, value: u32) -> Self {
        Self { value, error: Some(error), upper: None, single: false }
    }

    /// 単精度の小数の語 `bits` を ST(0) で返す。
    #[must_use]
    pub const fn single(bits: u32) -> Self {
        Self { value: bits, error: None, upper: None, single: true }
    }

    /// 64 ビットの戻り値の関数の答えなら、その値。
    #[must_use]
    pub fn long(self) -> Option<u64> {
        let [a, b, c, d] = self.value.to_le_bytes();
        self.upper.map(|upper| {
            let [e, f, g, h] = upper.to_le_bytes();
            u64::from_le_bytes([a, b, c, d, e, f, g, h])
        })
    }

    /// 64 ビットの値 `value` を返し、`error` があれば最後のエラーにする。
    #[must_use]
    pub const fn wide(error: Option<WinError>, value: u64) -> Self {
        let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
        Self { value: u32::from_le_bytes([a, b, c, d]), error, upper: Some(u32::from_le_bytes([e, f, g, h])), single: false }
    }
}

/// ウィンドウの手続きの答え (LRESULT)。番地の幅の値で、x64 の手続きは 64 ビットのどの値も返せる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct MessageAnswer(pub u64);

impl MessageAnswer {
    /// 32 ビットの答え `value` (LONG_PTR へは符号を広げる)。
    ///
    /// # 契約
    /// - 後: 下の語が `value` で、上の語はその符号 @test(a_message_answer_keeps_its_value)
    #[must_use]
    pub const fn short(value: u32) -> Self {
        let [a, b, c, d] = value.to_le_bytes();
        let fill = if d & 0x80 == 0 { 0 } else { u8::MAX };
        Self(u64::from_le_bytes([a, b, c, d, fill, fill, fill, fill]))
    }

    /// 下の語と上の語。置き場の大きさを抑えて覚えるときの形。
    ///
    /// # 契約
    /// - 後: [`MessageAnswer::from_halves`] で戻る @test(a_message_answer_keeps_its_value)
    #[must_use]
    pub const fn halves(self) -> Halves {
        let [a, b, c, d, e, f, g, h] = self.0.to_le_bytes();
        Halves { low: u32::from_le_bytes([a, b, c, d]), high: u32::from_le_bytes([e, f, g, h]) }
    }

    /// [`MessageAnswer::halves`] の逆。
    ///
    /// # 契約
    /// - 後: 下の語と上の語を並べた値 @test(a_message_answer_keeps_its_value)
    #[must_use]
    pub const fn from_halves(Halves { low, high }: Halves) -> Self {
        let ([a, b, c, d], [e, f, g, h]) = (low.to_le_bytes(), high.to_le_bytes());
        Self(u64::from_le_bytes([a, b, c, d, e, f, g, h]))
    }

    /// この答えを返す関数の答え: 32 ビットの値を符号で広げたものはその値、他は 64 ビットの値。
    ///
    /// # 契約
    /// - 後: 上の通り @test(a_message_answer_keeps_its_value)
    #[must_use]
    pub const fn answer(self) -> Answer {
        let [a, b, c, d, ..] = self.0.to_le_bytes();
        let low = u32::from_le_bytes([a, b, c, d]);
        if Self::short(low).0 == self.0 { Answer::new(low) } else { Answer::wide(None, self.0) }
    }
}

/// [`MessageAnswer`] の下の語と上の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Halves {
    /// 下の 32 ビット。
    pub low: u32,
    /// 上の 32 ビット。
    pub high: u32,
}

/// 答えずに止まる訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    /// 触れられない番地に触れた。呼んだ位置の access violation になる。
    Fault(MemFault),
    /// 扱わない使い方。関数の名前は表の行が付ける。
    Refused(Case),
    /// 資源の上限。
    Exhausted(kome::Resource),
    /// ホストの記憶域が、ゲストの結果にならない失敗を返した。
    Storage(StorageError),
    /// 内部の障害。
    Broken(Broken),
}

/// 訳をそのまま書く。試験は、止まらないはずの関数を `?` で呼べる。
impl core::fmt::Display for Halt {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(out, "{self:?}")
    }
}

impl core::error::Error for Halt {}

impl From<kome::Error> for Halt {
    fn from(error: kome::Error) -> Self {
        match error {
            kome::Error::Exhausted(resource) => Self::Exhausted(resource),
            kome::Error::Stale(_) | kome::Error::Refused(_) | kome::Error::Foreign | kome::Error::Broken(_) => Self::Broken(Broken::Kernel(error)),
        }
    }
}

/// 触れられない番地を、扱わない使い方 `reason` にする。例外にならず答えも測っていない番地の失敗に使う。他の結果は変えない。
///
/// # Errors
///
/// `result` の失敗。`Fault` は `Refused(reason)` になる。
pub fn refuse_fault<T>(result: Result<T, Halt>, reason: impl Into<Case>) -> Result<T, Halt> {
    match result {
        Err(Halt::Fault(_)) => Err(Halt::Refused(reason.into())),
        other @ (Ok(_) | Err(Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => other,
    }
}

/// 関数の外へ頼むこと。答えの型は頼みごとに決まるので、続きが別の頼みの答えを受け取ることは無い。
pub trait Ask {
    /// 済んだときに受け取るもの。
    type Reply;
}

/// 何も頼まない関数の頼み。値が作れないので、頼む一手は書けない。
impl Ask for core::convert::Infallible {
    type Reply = core::convert::Infallible;
}

/// 呼んだスレッドの最後のエラーの欄へ、呼んだ側の渡した番号をそのまま書く頼み (`WSASetLastError`)。番号は [`WinError`] の種類に限らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeepError(pub u32);

impl Ask for KeepError {
    type Reply = ();
}

/// 呼んだスレッドの最後のエラーの番号を読む頼み (`WSAGetLastError`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastError;

impl Ask for LastError {
    type Reply = u32;
}

/// 一手の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step<A, N> {
    /// 関数が終わった。
    Done(Answer),
    /// `A` を頼み、済んだら `N` から続ける。
    Ask(A, N),
}

/// 途中で止まる関数。
pub trait Operation {
    /// 引数の組。
    type Args: PortableArgs;
    /// 借りる状態。
    type State<'a>;
    /// 頼むこと。
    type Ask: Ask;
    /// 頼みが済んだ後の続き。
    type Next: Save + Clone + core::fmt::Debug + 'static;

    /// 呼ばれたとき。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn start(state: Self::State<'_>, args: Self::Args) -> Result<Step<Self::Ask, Self::Next>, Halt>;

    /// 頼みが済んだとき。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn resume(state: Self::State<'_>, next: Self::Next, reply: <Self::Ask as Ask>::Reply) -> Result<Step<Self::Ask, Self::Next>, Halt>;
}
