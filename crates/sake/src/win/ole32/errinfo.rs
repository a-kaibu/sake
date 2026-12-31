//! スレッドのエラーの情報の、実行の側。覚えと処理の関数は [`sake_ole32_core::errinfo`]。

use core::fmt::Debug;

use kome::ProcessId;
use sake_ole32_core::errinfo::calls::Informed;
use sake_ole32_core::errinfo::Entry;
use sake_ole32_core::request::{Request, Told};
use sake_save::Save;
use sake_winapi::invoke::Invoke;
use sake_winapi::word::Word;

use super::object::Method;
use crate::end::End;
use crate::guest::Va;
use crate::win::Env;
use crate::win::abi::{self, Guest};
use crate::win::cases::Ole32Case;
use crate::win::ctx::{Ctx, DllState};
use crate::win::step::{Arrived, Carried, Carry, Keep};

/// 呼んだスレッドのエラーの情報とメモリ。ole32 と oleaut32 の表の行が同じ覚えを見る。
pub fn informed<'a, D: DllState>(ctx: &'a mut Ctx<'_, '_, D>) -> Informed<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let word = ctx.view().word();
    let (win, env) = ctx.whole();
    Informed { guest: sake_winapi::guest::Guest::new(env, process), word, errors: &mut win.own.ole32.errors, thread }
}

impl<D: DllState> Carry<D> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        match self {
            Self::Error(error) => Ok(match error.carry(ctx, keep)? {
                Carried::Now((), keep) => Carried::Now(Told::Kept, keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
            Self::Call(invoke) => Ok(match invoke.carry(ctx, keep)? {
                Carried::Now(returned, keep) => Carried::Now(Told::Returned(returned), keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        Ok(Told::Returned(<Invoke as Carry<D>>::received(arrived)?))
    }
}

/// 終わるスレッドが手放す情報 `object` の Release の番地。
///
/// # 契約
/// - 拒む: 関数の表を読めなければ `SetErrorInfo` の `UnreadableHeldInfo`、kome の失敗なら `End`
/// - 後: 関数の表の Release の語 @test(sake::guests errgive::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn((ProcessId, Word), &mut Env, u32) -> Result<u32, End>)]
pub(in crate::win) fn releaser((process, word): (ProcessId, Word), env: &mut Env<'_>, object: u32) -> Result<u32, End> {
    const API: &str = "SetErrorInfo";
    // 番地は 4 GB より下なので、広い語でも下の 4 バイトが番地。
    let table = abi::read_value::<u32>(process, env, Va::new(object)).or_unsupported(API, Ole32Case::UnreadableHeldInfo)?;
    let at = Entry { table, slot: Method::Release.slot() }.at(word);
    abi::read_value::<u32>(process, env, Va::new(at)).or_unsupported(API, Ole32Case::UnreadableHeldInfo)
}
