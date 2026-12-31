//! セッションの一覧と問い合わせ。答えはヒープのブロックに置いて渡す。

use sake_winapi::encoding::Encoding;
use sake_advapi32_core::account::{MACHINE_NAME, USER_NAME};
use sake_kernel32_core::sessions::{Asked, Clock, Listing, Names, Refusal, Server, Told, query};
use sake_save::Save;
use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Servers;
use crate::Wtsapi32Case;
use crate::ask::Block;

const FALSE: u32 = 0;
const TRUE: u32 = 1;

/// 問い合わせの関数が借りる状態。
pub struct Querying<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 開いているサーバー。
    pub servers: &'a Servers,
    /// 答えに書く時刻。
    pub clock: Clock,
}

const fn form<const WIDE: bool>() -> Encoding {
    if WIDE { Encoding::Wide } else { Encoding::Ansi }
}

/// 出力先 `at` に書く。
fn put(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    match guest.write(at, bytes).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(Halt::Refused(Wtsapi32Case::UnwritableOut.into())),
    }
}

fn exhausted() -> Halt {
    Halt::Refused(Wtsapi32Case::HeapExhausted.into())
}

/// `WTSEnumerateSessions(サーバー, 予約, 版, 一覧の出力先, 数の出力先)`。
///
/// # 契約
/// - 拒む: 開いていないハンドル、取れないヒープ、書けない出力先は `Refused`
/// - 後: NULL の出力先は FALSE と 1784。予約が 0 でないか版が 1 でなければ出力先に 0 を書いて ERROR_INVALID_PARAMETER、`.` は
///   ERROR_ACCESS_DENIED、届かない相手は 1722。他は一覧と数を書いて TRUE と最後のエラー 0 @test(listing_sessions) @test(sake::guests wtsquery::the_default_host_matches_windows)
pub struct Enumerate<const WIDE: bool>;

/// [`Enumerate`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Listed {
    out: WordOut,
    count: Va,
}

impl<const WIDE: bool> Operation for Enumerate<WIDE> {
    type Args = (Handle, Number, Number, WordOut, Va);
    type State<'a> = Querying<'a>;
    type Ask = Block;
    type Next = Listed;

    fn start(mut state: Querying<'_>, (server, reserved, version, out, count): Self::Args) -> Result<Step<Block, Listed>, Halt> {
        if out.at().get() == 0 || count.get() == 0 {
            return Ok(Step::Done(Answer::fail(WinError::WTS_NULL_OUT, FALSE)));
        }
        let refused = if reserved.0 != 0 || version.0 != 1 {
            Some(WinError::INVALID_PARAMETER)
        } else {
            match state.servers.of(server)? {
                Server::Local => None,
                Server::Dot => Some(WinError::ACCESS_DENIED),
                Server::Remote => Some(WinError::code::<1722>()),
            }
        };
        if let Some(error) = refused {
            put(&mut state.guest, out.at(), &out.encoded(0))?;
            put(&mut state.guest, count, &[0; 4])?;
            return Ok(Step::Done(Answer::fail(error, FALSE)));
        }
        let size = sake_num::len32(Listing { base: 0, form: form::<WIDE>(), width: out.width() }.bytes().len()).ok_or_else(exhausted)?;
        Ok(Step::Ask(Block { size }, Listed { out, count }))
    }

    fn resume(mut state: Querying<'_>, next: Listed, block: Option<u32>) -> Result<Step<Block, Listed>, Halt> {
        let base = block.ok_or_else(exhausted)?;
        put(&mut state.guest, Va::new(base), &Listing { base, form: form::<WIDE>(), width: next.out.width() }.bytes())?;
        put(&mut state.guest, next.out.at(), &next.out.encoded(base))?;
        put(&mut state.guest, next.count, &Listing::COUNT.to_le_bytes())?;
        Ok(Step::Done(Answer::fail(WinError::SUCCESS, TRUE)))
    }
}

/// `WTSQuerySessionInformation(サーバー, セッション, 種類, 入れ物の出力先, 長さの出力先)`。
///
/// # 契約
/// - 拒む: 開いていないハンドル、取れないヒープ、書けない出力先は `Refused`
/// - 後: NULL の出力先は FALSE と 1784。この機械でない相手は ERROR_INVALID_PARAMETER。他は [`query`] の答え。失敗は出力先に触れない @test(asking_about_a_session) @test(sake::guests wtsquery::the_default_host_matches_windows)
pub struct Query<const WIDE: bool>;

/// [`Query`] の続き。
#[derive(Clone, Debug, Save)]
pub struct Queried {
    out: WordOut,
    size: Va,
    bytes: Vec<u8>,
    told: Told,
}

/// 問い合わせの失敗の Win32 のエラー。
#[flux_rs::spec(fn(Refusal) -> WinError)]
const fn refused(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::NotFound => WinError::FILE_NOT_FOUND,
        Refusal::InvalidParameter => WinError::INVALID_PARAMETER,
        Refusal::NotSupported => WinError::NOT_SUPPORTED,
        Refusal::Unavailable => WinError::code::<1722>(),
        Refusal::OutOfRange => WinError::code::<1733>(),
        Refusal::Silent => WinError::SUCCESS,
    }
}

impl<const WIDE: bool> Operation for Query<WIDE> {
    type Args = (Handle, Number, Number, WordOut, Va);
    type State<'a> = Querying<'a>;
    type Ask = Block;
    type Next = Queried;

    fn start(state: Querying<'_>, (server, session, kind, out, size): Self::Args) -> Result<Step<Block, Queried>, Halt> {
        if out.at().get() == 0 || size.get() == 0 {
            return Ok(Step::Done(Answer::fail(WinError::WTS_NULL_OUT, FALSE)));
        }
        if state.servers.of(server)? != Server::Local {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
        }
        let names = Names { user: USER_NAME, computer: MACHINE_NAME };
        let answer = match query(Asked { session: session.0, kind: kind.0, form: form::<WIDE>() }, &names, &state.clock) {
            Ok(answer) => answer,
            Err(refusal) => return Ok(Step::Done(Answer::fail(refused(refusal), FALSE))),
        };
        let len = sake_num::len32(answer.bytes.len()).ok_or_else(exhausted)?;
        Ok(Step::Ask(Block { size: len }, Queried { out, size, bytes: answer.bytes, told: answer.told }))
    }

    fn resume(mut state: Querying<'_>, next: Queried, block: Option<u32>) -> Result<Step<Block, Queried>, Halt> {
        let base = block.ok_or_else(exhausted)?;
        let len = sake_num::len32(next.bytes.len()).ok_or_else(exhausted)?;
        put(&mut state.guest, Va::new(base), &next.bytes)?;
        put(&mut state.guest, next.out.at(), &next.out.encoded(base))?;
        put(&mut state.guest, next.size, &len.to_le_bytes())?;
        Ok(Step::Done(match next.told {
            Told::Unchanged => Answer::new(TRUE),
            Told::Success => Answer::fail(WinError::SUCCESS, TRUE),
            Told::NoToken => Answer::fail(WinError::NO_TOKEN, TRUE),
        }))
    }
}
