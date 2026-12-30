//! 開いた流れの関数。Windows に入っている駆動部の流れはここで答え、足した駆動部の流れは仕事の手順を頼む。決まりは Windows 実機
//! (guest/acmstream.golden・guest/acmmode.golden・guest/acmuser.golden) で測った。

use sake_winapi::args::{AcmHandle, DataLength, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};
use sake_winapi::error::WinError;

use crate::answers::{INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED};
use crate::calls::plain;
use crate::cases::Msacm32Case;
use crate::drivers;
use crate::format::Conversion;
use crate::state::Begun;
use crate::state::handles::Handles;

pub mod headers;
#[cfg(test)]
mod tests;

/// 流れの関数が借りる状態。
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

/// 流れの関数の一手。
pub type Turn = Step<Drive, ()>;

/// 一つの流れの関数の、呼ばれたときの中身。
pub trait Call {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼ばれたとき。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn start(view: View<'_>, args: Self::Args) -> Result<Turn, Halt>;
}

/// 流れの関数 `C`。仕事を頼んだ後は戻ってこないので、続きは無い。
pub struct Driven<C>(core::marker::PhantomData<C>);

impl<C: Call> Operation for Driven<C> {
    type Args = C::Args;
    type State<'a> = View<'a>;
    type Ask = Drive;
    type Next = ();

    fn start(view: View<'_>, args: Self::Args) -> Result<Turn, Halt> {
        C::start(view, args)
    }

    fn resume(_: View<'_>, (): (), reply: core::convert::Infallible) -> Result<Turn, Halt> {
        match reply {}
    }
}

/// 変換 `conversion` の駆動部を使った関数の答え。別のファイルの駆動部は最後のエラーを 0 にする。
pub(crate) const fn used(conversion: &Conversion, value: u32) -> Answer {
    if conversion.by_codec() { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) }
}

/// 足した駆動部の流れ `handle` なら、その開いた流れ。
pub(crate) fn own_flow(handles: &Handles, handle: u32) -> Option<Begun> {
    handles.flows.get(&handle).map(|flow| flow.begun)
}

/// 書けない出力先を扱わない使い方にして書く。
pub(crate) fn put(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    refuse_fault(guest.write(at, bytes), Msacm32Case::UnwritableOut)
}

/// acmStreamClose。
pub type Close = Driven<CloseCall>;

/// [`Close`] の中身。
pub enum CloseCall {}

impl Call for CloseCall {
    type Args = (AcmHandle, Flags);

    fn start(view: View<'_>, (handle, flags): Self::Args) -> Result<Turn, Halt> {
        let handles = view.handles;
        let answer = plain(handles.streaming(handle.0), flags.0);
        if answer != NOERROR {
            return Ok(Step::Done(Answer::new(answer)));
        }
        if handles.holds_header(handle.0) {
            return Ok(Step::Done(Answer::new(INVALPARAM)));
        }
        if let Some(begun) = own_flow(handles, handle.0) {
            return Ok(Step::Ask(Drive(drivers::Operation::End { handle: handle.0, begun }), ()));
        }
        Ok(Step::Done(match handles.streams.remove(&handle.0) {
            Some(stream) => used(&stream.conversion, NOERROR),
            None => Answer::new(NOERROR),
        }))
    }
}

/// acmStreamSize。
pub type Size = Driven<SizeCall>;

/// [`Size`] の中身。
pub enum SizeCall {}

impl Call for SizeCall {
    type Args = (AcmHandle, DataLength, Va, Flags);

    fn start(mut view: View<'_>, (handle, bytes, out, flags): Self::Args) -> Result<Turn, Halt> {
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALPARAM)));
        }
        put(&mut view.guest, out, &0_u32.to_le_bytes())?;
        let handles = view.handles;
        let refusal = if !handles.streaming(handle.0) {
            Some(INVALHANDLE)
        } else if flags.0 > 1 {
            Some(NOTSUPPORTED)
        } else {
            (bytes.0 == 0).then_some(INVALPARAM)
        };
        if let Some(answer) = refusal {
            return Ok(Step::Done(Answer::new(answer)));
        }
        if let Some(begun) = own_flow(handles, handle.0) {
            let operation = drivers::Operation::Size { begun, bytes: bytes.0, back: flags.0 == 1, out: out.get() };
            return Ok(Step::Ask(Drive(operation), ()));
        }
        let Some(conversion) = handles.streams.get(&handle.0).map(|stream| stream.conversion) else { return Ok(Step::Done(Answer::new(INVALHANDLE))) };
        let size = if flags.0 == 0 { conversion.forward(bytes.0) } else { conversion.backward(bytes.0) };
        let Some(size) = size else { return Ok(Step::Done(used(&conversion, NOTPOSSIBLE))) };
        put(&mut view.guest, out, &size.to_le_bytes())?;
        Ok(Step::Done(used(&conversion, NOERROR)))
    }
}
