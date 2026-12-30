//! EnumPropsA・EnumPropsW・EnumPropsExA・EnumPropsExW。
//!
//! Windows 実機で測った規則:
//! - 始めの並びを写してから順に呼び返す。呼び返しが外したプロパティも、名前のアトムが残っていれば渡す。名前のアトムが消えていれば
//!   (初めから表に無い番号でも) 最後のエラーを ERROR_INVALID_HANDLE にして飛ばす。整数のアトムは番号のまま渡す。
//! - 呼び返しが 0 を返せばそこで止まる。答えは最後の呼び返しの答えで、一度も呼ばなければ -1。

use sake_kernel32_core::atoms::FIRST_STRING_ATOM;
use sake_kernel32_core::codepage::ansi;
use sake_kernel32_core::encoding::Encoding;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::invoke::{Argument, Invoke, Reporting, Returned};
use sake_winapi::portable::{CodeAt, LongPtr};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Prop;
use super::calls::{Properties, refused};
use crate::cases::User32Case;

/// 列挙が一度も呼び返さなかったときの答え (-1)。
const NONE_CALLED: u32 = u32::MAX;

/// 途中の列挙。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 呼び返しに渡すウィンドウ。
    hwnd: Hwnd,
    /// 呼び返し。
    target: u32,
    /// 名前の文字の形。
    encoding: Encoding,
    /// 呼び返しの四つ目の引数 (`EnumPropsEx*` だけ)。
    data: Option<u64>,
    /// まだ渡していないプロパティ (次に渡すものが最後)。
    rest: Vec<Prop>,
}

/// 名前 `units` の、呼び返しへ渡す 0 終わりのバイト。A 版は既定のコードページ、W 版は UTF-16。
fn spelled(state: &Properties<'_>, encoding: Encoding, units: &[u16]) -> Result<Vec<u8>, Halt> {
    let mut bytes = match encoding {
        Encoding::Ansi => ansi(units, state.code_page).ok_or_else(|| refused(User32Case::PropNameOutsideCodePage))?,
        Encoding::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
    };
    bytes.extend(encoding.terminator());
    Ok(bytes)
}

impl Walk {
    /// 残りの次のプロパティを呼び返しへ渡す。残りが無ければ `answer`。
    fn next(mut self, state: &Properties<'_>, answer: u32) -> Result<Step<Reporting, Self>, Halt> {
        let mut error = None;
        while let Some(prop) = self.rest.pop() {
            let name = if prop.atom < FIRST_STRING_ATOM {
                Argument::Value(u32::from(prop.atom))
            } else {
                let Some(units) = state.atoms.name(prop.atom) else {
                    error = Some(WinError::INVALID_HANDLE);
                    continue;
                };
                Argument::Block(spelled(state, self.encoding, units)?)
            };
            let mut args = vec![Argument::Value(self.hwnd.0), name, Argument::Value(prop.data)];
            args.extend(self.data.map(Argument::LongPtr));
            let invoke = Invoke { target: self.target, args };
            return Ok(Step::Ask(Reporting { error: error.map(WinError::number), invoke }, self));
        }
        Ok(Step::Done(match error {
            Some(error) => Answer::fail(error, answer),
            None => Answer::new(answer),
        }))
    }
}

/// 列挙を始める。
fn start(state: &Properties<'_>, encoding: Encoding, (hwnd, target): (Hwnd, CodeAt), data: Option<LongPtr>) -> Result<Step<Reporting, Walk>, Halt> {
    if let Some(answer) = state.lost(hwnd, NONE_CALLED)? {
        return Ok(Step::Done(answer));
    }
    let rest = state.props.of(hwnd).iter().rev().copied().collect();
    Walk { hwnd, target: target.at().get(), encoding, data: data.map(|data| data.0), rest }.next(state, NONE_CALLED)
}

/// 呼び返しが戻った後: 0 なら止めて 0、他は次のプロパティへ。
fn returned(state: &Properties<'_>, walk: Walk, reply: &Returned) -> Result<Step<Reporting, Walk>, Halt> {
    if reply.value == 0 { Ok(Step::Done(Answer::new(0))) } else { walk.next(state, reply.value) }
}

macro_rules! enumeration {
    ($(#[$doc:meta])* $name:ident, $encoding:ident, $args:ty, |$bound:ident| $call:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Properties<'a>;
            type Ask = Reporting;
            type Next = Walk;

            fn start(state: Properties<'_>, $bound: $args) -> Result<Step<Reporting, Walk>, Halt> {
                let (window, data) = $call;
                start(&state, Encoding::$encoding, window, data)
            }

            fn resume(state: Properties<'_>, next: Walk, reply: Returned) -> Result<Step<Reporting, Walk>, Halt> {
                returned(&state, next, &reply)
            }
        }
    };
}

enumeration!(
    /// EnumPropsA。
    EnumPropsA, Ansi, (Hwnd, CodeAt), |args| (args, None)
);
enumeration!(
    /// EnumPropsW。
    EnumPropsW, Wide, (Hwnd, CodeAt), |args| (args, None)
);
enumeration!(
    /// EnumPropsExA。
    EnumPropsExA, Ansi, (Hwnd, CodeAt, LongPtr), |args| ((args.0, args.1), Some(args.2))
);
enumeration!(
    /// EnumPropsExW。
    EnumPropsExW, Wide, (Hwnd, CodeAt, LongPtr), |args| ((args.0, args.1), Some(args.2))
);
