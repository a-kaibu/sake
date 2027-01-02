//! 番地を答える関数 (wglGetProcAddress・wglGetDefaultProcAddress・glGetString)。番地は殻が決めるので、尋ねてから答える。

use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::calls::Wgl;
use crate::context::Context;
use crate::error::GlError;
use crate::query::{DRIVER_EXTENSIONS, GlString};

#[cfg(test)]
mod tests;

/// 拡張の名前の最も長いもの (29 文字) より長ければ、どの名前でもない。
const LONGEST: usize = 64;

/// 番地を引く表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    /// 今の文脈の実装 (wglGetProcAddress)。ドライバーのある機械では、ドライバーの表。
    Current,
    /// opengl32 の持つ実装 (wglGetDefaultProcAddress)。
    Generic,
}

/// 名前の関数の番地を殻に尋ねる頼み。表に無ければ `None`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcAddress {
    /// 尋ねる名前。
    pub name: Vec<u8>,
    /// 引く表。
    pub table: Table,
}

impl Ask for ProcAddress {
    type Reply = Option<u32>;
}

/// 文字列の、ゲストから見える番地を殻に尋ねる頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextAddress(pub GlString);

impl Ask for TextAddress {
    type Reply = Va;
}

/// 拡張の名前の一つの、ゲストから見える番地を殻に尋ねる頼み ([`DRIVER_EXTENSIONS`] の番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtensionAddress(pub u32);

impl Ask for ExtensionAddress {
    type Reply = Va;
}

/// GL_EXTENSIONS。
const EXTENSIONS: u32 = 0x1f03;

/// glGetStringi。誤りと、文脈の無いときは NULL。
#[derive(Debug)]
pub struct GetStringi;

impl Operation for GetStringi {
    type Args = (GlEnum, GlEnum);
    type State<'a> = Wgl<'a>;
    type Ask = ExtensionAddress;
    type Next = ();

    fn start(state: Wgl<'_>, (GlEnum(name), GlEnum(index)): (GlEnum, GlEnum)) -> Result<Step<ExtensionAddress, ()>, Halt> {
        let known = state.driver.current_state(state.thread).and_then(|(context, _)| {
            let asked = context.outside().and_then(|()| {
                if name != EXTENSIONS {
                    return Err(GlError::InvalidEnum);
                }
                let count = DRIVER_EXTENSIONS.split(' ').count();
                (usize::try_from(index).is_ok_and(|index| index < count)).then_some(index).ok_or(GlError::InvalidValue)
            });
            context.noted(asked)
        });
        Ok(match known {
            Some(index) => Step::Ask(ExtensionAddress(index), ()),
            None => Step::Done(Answer::new(0)),
        })
    }

    fn resume(_state: Wgl<'_>, (): (), at: Va) -> Result<Step<ExtensionAddress, ()>, Halt> {
        Ok(Step::Done(Answer::new(at.get())))
    }
}

/// 名前を引いて、見つからなければ ERROR_PROC_NOT_FOUND。
fn named(mut state: Wgl<'_>, name: Va, table: Table) -> Result<Step<ProcAddress, ()>, Halt> {
    Ok(match state.guest.c_string(name, LONGEST)? {
        Some(name) => Step::Ask(ProcAddress { name, table }, ()),
        None => Step::Done(not_found()),
    })
}

const fn not_found() -> Answer {
    Answer::fail(WinError::code::<127>(), 0)
}

const fn found(address: Option<u32>) -> Answer {
    match address {
        Some(address) => Answer::new(address),
        None => not_found(),
    }
}

/// wglGetProcAddress (`CURRENT`) と wglGetDefaultProcAddress。前者は今の文脈が無ければ ERROR_INVALID_HANDLE で名前を読まず、後者は文脈が
/// 無くても番地を答える。
#[derive(Debug)]
pub struct GetProcAddress<const CURRENT: bool>;

/// wglGetProcAddress。
pub type GetCurrentProcAddress = GetProcAddress<true>;
/// wglGetDefaultProcAddress。
pub type GetDefaultProcAddress = GetProcAddress<false>;

impl<const CURRENT: bool> Operation for GetProcAddress<CURRENT> {
    type Args = (Va,);
    type State<'a> = Wgl<'a>;
    type Ask = ProcAddress;
    type Next = ();

    fn start(state: Wgl<'_>, (name,): (Va,)) -> Result<Step<ProcAddress, ()>, Halt> {
        if CURRENT && !state.driver.is_current(state.thread) {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, 0)));
        }
        named(state, name, if CURRENT { Table::Current } else { Table::Generic })
    }

    fn resume(_state: Wgl<'_>, (): (), address: Option<u32>) -> Result<Step<ProcAddress, ()>, Halt> {
        Ok(Step::Done(found(address)))
    }
}

/// glGetString。誤りと、文脈の無いときは NULL。
#[derive(Debug)]
pub struct GetString;

impl Operation for GetString {
    type Args = (GlEnum,);
    type State<'a> = Wgl<'a>;
    type Ask = TextAddress;
    type Next = ();

    fn start(state: Wgl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Step<TextAddress, ()>, Halt> {
        let text = state.driver.current_state(state.thread).and_then(|(context, _)| context.noted(Context::text(name)));
        Ok(match text {
            Some(text) => Step::Ask(TextAddress(text), ()),
            None => Step::Done(Answer::new(0)),
        })
    }

    fn resume(_state: Wgl<'_>, (): (), at: Va) -> Result<Step<TextAddress, ()>, Halt> {
        Ok(Step::Done(Answer::new(at.get())))
    }
}
