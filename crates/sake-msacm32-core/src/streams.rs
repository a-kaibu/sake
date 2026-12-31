//! 開いた流れの関数。Windows に入っている駆動部の流れはここで答え、足した駆動部の流れは仕事の手順を頼む。決まりは Windows 実機
//! (guest/acmstream.golden・guest/acmmode.golden・guest/acmuser.golden) で測った。

use sake_winapi::args::{AcmHandle, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::error::WinError;

use crate::answers::{INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED};
use crate::calls::plain;
use crate::driven::{Call, Drive, Driven, Turn, View, put};
use crate::drivers;
use crate::format::Conversion;
use crate::state::Begun;
use crate::state::handles::Handles;

pub mod headers;
pub mod layout;
#[cfg(test)]
mod tests;

/// 変換 `conversion` の駆動部を使った関数の答え。別のファイルの駆動部は最後のエラーを 0 にする。
pub(crate) const fn used(conversion: &Conversion, value: u32) -> Answer {
    if conversion.by_codec() { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) }
}

/// 足した駆動部の流れ `handle` なら、その開いた流れ。
pub(crate) fn own_flow(handles: &Handles, handle: u32) -> Option<Begun> {
    handles.flows.get(&handle).map(|flow| flow.begun)
}

/// acmStreamClose。
pub type Close = Driven<CloseCall>;

/// [`Close`] の中身。
pub enum CloseCall {}

impl Call for CloseCall {
    type State<'a> = View<'a>;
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
    type State<'a> = View<'a>;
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
