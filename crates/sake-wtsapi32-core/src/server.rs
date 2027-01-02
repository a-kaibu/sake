//! 端末のサーバーとセッションの問い合わせ (`WTSOpenServer`・`WTSCloseServer`・`WTSEnumerateSessions`・
//! `WTSQuerySessionInformation`・`WTSFreeMemory`)。
//!
//! 答えは Windows 実機 (guest/wtsquery.golden) で測った。中身は [`sake_kernel32_core::sessions`] が作る。サーバーのハンドルは
//! ヒープのブロックの番地で、`.` と届かない名前も開けて、問い合わせで失敗する。

mod query;
#[cfg(test)]
mod tests;

pub use query::{Enumerate, Listed, Queried, Query, Querying};

use std::marker::PhantomData;

use sake_advapi32_core::account::MACHINE_NAME;
use sake_kernel32_core::sessions::Server;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Handle;
use sake_winapi::encoding::{Encoding, Form};
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::Wtsapi32Case;
use crate::ask::Block;
use sake_winapi::alloc::Release;

/// サーバーのハンドルにするブロックのバイト数。
const HANDLE_SIZE: u32 = 4;
/// 読むサーバーの名前の最も長い文字数。
const NAME_LIMIT: usize = 260;

/// `WTSOpenServer` で開いて閉じていないハンドル (ヒープのブロックの番地) と相手。
#[derive(Debug, Default, Save)]
pub struct Servers(BTreeMap<u32, Server>);

impl Servers {
    /// ハンドル `server` の相手。NULL (WTS_CURRENT_SERVER_HANDLE) はこの機械。
    ///
    /// # 契約
    /// - 拒む: 開いていないハンドルは `Refused`
    /// - 後: 開いた相手 @test(opening_and_closing_a_server)
    fn of(&self, server: Handle) -> Result<Server, Halt> {
        if server.0 == 0 {
            return Ok(Server::Local);
        }
        self.0.get(&server.0).copied().ok_or(Halt::Refused(Wtsapi32Case::UnknownServer.into()))
    }
}

/// サーバーの関数が借りる状態。
pub struct Serving<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 開いているサーバー。
    pub servers: &'a mut Servers,
}

/// 名前を読んで相手を決める。空の番地は空の名前。
fn named(guest: &mut Guest<'_>, name: Va, encoding: Encoding) -> Result<Server, Halt> {
    let unreadable = || Halt::Refused(Wtsapi32Case::UnreadableServerName.into());
    if name.get() == 0 {
        return Ok(Server::named(&[], MACHINE_NAME));
    }
    let units: Vec<u16> = match encoding {
        Encoding::Wide =>         guest.wide_string(name, NAME_LIMIT).or_fault()?.ok().flatten().ok_or_else(unreadable)?,
        Encoding::Ansi =>         guest.c_string(name, NAME_LIMIT).or_fault()?.ok().flatten().ok_or_else(unreadable)?.into_iter().map(u16::from).collect(),
    };
    Ok(Server::named(&units, MACHINE_NAME))
}

/// `WTSOpenServerA` と `WTSOpenServerW`。
///
/// # 契約
/// - 拒む: 読めない名前と取れないヒープは `Refused`
/// - 後: ハンドルを返して最後のエラーを 0 にする @test(opening_and_closing_a_server) @test(sake::guests wtsquery::the_default_host_matches_windows)
pub struct Open<F>(PhantomData<F>);

/// [`Open`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Opening {
    server: Server,
}

impl<F: Form> Operation for Open<F> {
    type Args = (Va,);
    type State<'a> = Serving<'a>;
    type Ask = Block;
    type Next = Opening;

    fn start(mut state: Serving<'_>, (name,): (Va,)) -> Result<Step<Block, Opening>, Halt> {
        let server = named(&mut state.guest, name, F::ENCODING)?;
        Ok(Step::Ask(Block { size: HANDLE_SIZE }, Opening { server }))
    }

    fn resume(state: Serving<'_>, next: Opening, block: Option<u32>) -> Result<Step<Block, Opening>, Halt> {
        let handle = block.ok_or(Halt::Refused(Wtsapi32Case::HeapExhausted.into()))?;
        state.servers.0.insert(handle, next.server);
        Ok(Step::Done(Answer::fail(sake_winapi::error::WinError::SUCCESS, handle)))
    }
}

/// `WTSCloseServer(ハンドル)`。
///
/// # 契約
/// - 拒む: 開いていないハンドルは `Refused`
/// - 後: NULL は何もしない。他はハンドルを閉じる。最後のエラーは変えない @test(opening_and_closing_a_server) @test(sake::guests wtsquery::the_default_host_matches_windows)
pub struct Close;

/// [`Close`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Closing;

impl Operation for Close {
    type Args = (Handle,);
    type State<'a> = Serving<'a>;
    type Ask = Release;
    type Next = Closing;

    fn start(state: Serving<'_>, (server,): (Handle,)) -> Result<Step<Release, Closing>, Halt> {
        if server.0 == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        state.servers.0.remove(&server.0).ok_or(Halt::Refused(Wtsapi32Case::UnknownServer.into()))?;
        Ok(Step::Ask(Release { block: server.0 }, Closing))
    }

    fn resume(_: Serving<'_>, _: Closing, freed: bool) -> Result<Step<Release, Closing>, Halt> {
        if freed { Ok(Step::Done(Answer::new(0))) } else { Err(Halt::Refused(Wtsapi32Case::UnknownServer.into())) }
    }
}

/// `WTSFreeMemory(番地)`。
///
/// # 契約
/// - 拒む: この関数群が渡したのでない番地は `Refused`
/// - 後: NULL は何もしない。他はブロックを返す。最後のエラーは変えない @test(freeing_memory) @test(sake::guests wtsquery::the_default_host_matches_windows)
pub struct Free;

/// [`Free`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Freed;

impl Operation for Free {
    type Args = (Va,);
    type State<'a> = Serving<'a>;
    type Ask = Release;
    type Next = Freed;

    fn start(_: Serving<'_>, (memory,): (Va,)) -> Result<Step<Release, Freed>, Halt> {
        if memory.get() == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        Ok(Step::Ask(Release { block: memory.get() }, Freed))
    }

    fn resume(_: Serving<'_>, _: Freed, freed: bool) -> Result<Step<Release, Freed>, Halt> {
        if freed { Ok(Step::Done(Answer::new(0))) } else { Err(Halt::Refused(Wtsapi32Case::ForeignMemory.into())) }
    }
}
