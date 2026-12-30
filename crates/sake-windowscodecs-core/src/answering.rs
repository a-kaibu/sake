//! core の方法に共通の、答え方。

use crate::source::Unread;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Step};

use crate::cases::WindowscodecsCase;
use crate::refusal::{Refusal, code};

/// 方法が途中で終わる訳。
#[derive(Debug)]
pub(crate) enum Stop {
    /// 失敗の答え。
    Refused(Refusal),
    /// 答えずに止まる。
    Halted(Halt),
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<Halt> for Stop {
    fn from(halt: Halt) -> Self {
        Self::Halted(halt)
    }
}

/// 方法の答え: 成功は S_OK。
///
/// # 契約
/// - 後: 失敗の答えは HRESULT にする @test(sake_windowscodecs_core::palette::tests::null_pointers_are_invalid_arguments)
pub(crate) const fn settled(result: Result<(), Stop>) -> Result<Answer, Halt> {
    match result {
        Ok(()) => Ok(Answer::new(0)),
        Err(Stop::Refused(refusal)) => Ok(Answer::new(code(refusal))),
        Err(Stop::Halted(halt)) => Err(halt),
    }
}

/// ポインタが NULL でないこと。
pub(crate) const fn given(addr: u32) -> Result<(), Refusal> {
    if addr == 0 { Err(Refusal::InvalidArgument) } else { Ok(()) }
}

/// そのインターフェイスでない物を使った止まり方。
pub(crate) fn foreign() -> Halt {
    Halt::Refused(WindowscodecsCase::NotWicObject.into())
}

/// NULL でない出力先 `out` へ `bytes` を書く。
pub(crate) fn put(guest: &mut Guest<'_>, out: Va, bytes: &[u8]) -> Result<(), Stop> {
    given(out.get())?;
    Ok(guest.write(out, bytes)?)
}

/// 引けた GUID を、NULL でない出力先へ書いて S_OK。
pub(crate) fn told_guid(found: Result<[u8; 16], Halt>, mut guest: Guest<'_>, out: Va) -> Result<Answer, Halt> {
    let guid = found?;
    settled(put(&mut guest, out, &guid))
}

/// 源をたどって答えられない訳の止まり方。
impl From<Unread> for Stop {
    fn from(unread: Unread) -> Self {
        match unread {
            Unread::Refused(refusal) => Self::Refused(refusal),
            Unread::Foreign => Self::Halted(Halt::Refused(WindowscodecsCase::ForeignSource.into())),
            Unread::Stranger | Unread::Missing => Self::Halted(foreign()),
        }
    }
}

/// 止まるなら答え、そうでなければ続き。
///
/// # 契約
/// - 後: 失敗の答えは終わりの一歩にする @test(sake_windowscodecs_core::converting::initializing::tests::a_failed_conversion_drops_its_converter)
pub(crate) fn stepped<A, N>(result: Result<Step<A, N>, Stop>) -> Result<Step<A, N>, Halt>
where
    A: Ask,
{
    match result {
        Ok(step) => Ok(step),
        Err(stop) => settled(Err(stop)).map(Step::Done),
    }
}
