//! core の形の msacm32 の関数が共に使う、借りる状態と、足した駆動部への仕事の頼み。

use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use crate::cases::Msacm32Case;
use crate::drivers;
use crate::state::handles::Handles;

/// 関数が借りる状態。
pub struct View<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 開いたものと足したもの。
    pub handles: &'a mut Handles,
}

/// 足した駆動部への仕事を始める頼み。駆動部の手続きへの知らせを進める側が、そのまま関数の答えを返すので、戻ってこない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive(pub drivers::Operation);

impl Ask for Drive {
    type Reply = core::convert::Infallible;
}

/// 仕事を頼む関数の一手。
pub type Turn = Step<Drive, ()>;

/// 仕事を頼んで終わる関数の、呼ばれたときの中身。
pub trait Call {
    /// 借りる状態。
    type State<'a>;

    /// 引数の組。
    type Args: PortableArgs;

    /// 呼ばれたとき。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn start(view: Self::State<'_>, args: Self::Args) -> Result<Turn, Halt>;
}

/// 仕事を頼んで終わる関数 `C`。仕事を頼んだ後は戻ってこないので、続きは無い。
pub struct Driven<C>(core::marker::PhantomData<C>);

impl<C: Call> Operation for Driven<C> {
    type Args = C::Args;
    type State<'a> = C::State<'a>;
    type Ask = Drive;
    type Next = ();

    fn start(view: C::State<'_>, args: Self::Args) -> Result<Turn, Halt> {
        C::start(view, args)
    }

    fn resume(_: C::State<'_>, (): (), reply: core::convert::Infallible) -> Result<Turn, Halt> {
        match reply {}
    }
}

/// 書けない出力先を扱わない使い方にして書く。
pub(crate) fn put(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    refuse_fault(guest.write(at, bytes), Msacm32Case::UnwritableOut)
}

/// 値 `value` の答え。`clears` なら最後のエラーを 0 にする。
pub(crate) const fn answered(clears: bool, value: u32) -> Answer {
    if clears { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) }
}
