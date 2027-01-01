//! 構造化例外 (SEH) の配送を、Windows の実行につなぐ。配送の中身は [`sake_kernel32_core::exception`]。

use sake_cpu::Cpu;
use sake_kernel32_core::exception::bottom::bottom_called;
use sake_kernel32_core::exception::guard::{guard_called, leave};
use sake_kernel32_core::exception::requests::{RAISE_SITE, Request, raise_exception, raise_status, report_failure, requested, rtl_unwind};
use sake_kernel32_core::exception::returned::{exception_returned, nested_called};
use sake_kernel32_core::exception::thread::{Back, Delivering, Gates, Outcome, Stack, exception_list, set_exception_list};
use sake_kernel32_core::exception::vectored::List;
use sake_kernel32_core::exception::{answers::Nested, dispatch};
use sake_winapi::step::Halt;

use crate::win::abi;
use crate::win::api::{Api, At, FALSE, api};
use crate::win::args::{ExceptionCode, Flags, Number};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::step::{ended, halted, touched};
use crate::win::*;

const _: () = assert!(RAISE_SITE < GATE_SLOT);

/// 例外の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "RaiseException", raise),
    api!(Kernel32, "RtlUnwind", unwind),
];

/// `RaiseException(dwExceptionCode, dwExceptionFlags, nNumberOfArguments, lpArguments)`。
fn raise(ctx: &mut Ctx<'_, '_, Kernel32>, args: (ExceptionCode, Flags, Number, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    let process = ctx.process();
    match raise_exception(sake_winapi::guest::Guest::new(ctx.env(), process), Va::new(at.eip), args) {
        Ok(request) => Ok(Reply::Seh(request)),
        Err(halt) => halted("RaiseException", at, halt),
    }
}

/// `RtlUnwind(TargetFrame, TargetIp, ExceptionRecord, ReturnValue)`。
const fn unwind(_: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Va, Number)) -> Result<Reply, End> {
    Ok(Reply::Seh(rtl_unwind(args)))
}

/// kernelbase.dll の関数の中の RtlRaiseStatus。
pub const fn raising(ctx: &mut Ctx<'_, '_, Kernel32>, (status,): (ExceptionCode,)) -> Result<Reply, End> {
    Ok(Reply::Seh(raise_status(Va::new(ctx.at().eip), status)))
}

/// kernelbase.dll の関数の中の RtlReportFatalFailure。
pub const fn failing(ctx: &mut Ctx<'_, '_, Kernel32>, args: (ExceptionCode, Va)) -> Result<Reply, End> {
    Ok(Reply::Seh(report_failure(Va::new(ctx.at().eip), args)))
}

/// 例外を配るスレッドと、そのプロセスの実行。
struct Thread<'a, 'e> {
    win: &'a mut Windows,
    env: &'a mut Env<'e>,
    id: ThreadId,
}

sake_winapi::forward_memory!(Thread<'_, '_>, env);

/// スレッドの状態が無い障害。
const GONE: Halt = Halt::Broken(Broken::State("スレッドの状態が無い"));

impl Delivering for Thread<'_, '_> {
    fn process(&self) -> ProcessId {
        self.win.core.process
    }

    fn cpu(&mut self) -> Result<&mut Cpu, Halt> {
        self.win.core.threads.get_mut(&self.id).map(|entry| &mut entry.cpu).ok_or(GONE)
    }

    fn environment(&self) -> Result<Va, Halt> {
        self.win.core.threads.get(&self.id).map(|entry| entry.teb).ok_or(GONE)
    }

    fn gates(&self) -> Gates {
        Windows::exception_gates()
    }

    fn guards(&self, handler: u32) -> bool {
        self.win.is_guard(handler)
    }

    fn callable(&mut self, handler: u32) -> Result<bool, Halt> {
        if !self.win.image_allows(handler) {
            return Ok(false);
        }
        match abi::probe(self.win.core.process, self.env, Va::new(handler), 1, sake_cpu::exec::Access::Execute) {
            Ok(()) => Ok(true),
            Err(abi::GuestError::Fault(_)) => Ok(false),
            Err(error @ abi::GuestError::End(_)) => Err(touched(error)),
        }
    }

    fn filter(&self) -> Option<u32> {
        // x64 のプログラムの関数は x64 の呼び出し規約なので、32 ビットの配送からは呼ばず、終わりが例外の名前を持って止まる。
        let filter = self.win.own.kernel32.top_filter;
        (filter != 0 && !self.wide()).then_some(filter)
    }

    fn following(&self, list: List, after: Option<u32>) -> Option<(u32, u32)> {
        self.win.own.kernel32.vectored.following(list, after)
    }

    fn wide(&self) -> bool {
        self.win.is_wide()
    }

    fn release(&mut self, block: u32) {
        self.win.own.kernel32.heaps.process.free(block);
    }

    fn abandon(&mut self, registration: u32) -> Result<Option<Back>, Halt> {
        let entry = self.win.core.threads.get_mut(&self.id).ok_or(GONE)?;
        Ok(entry.abandon_guarded(registration).map(|Frame { ret, esp }| Back { ret, esp }))
    }
}

impl Windows {
    /// ゲストの中で例外が起きた: スレッドのスタックへ CONTEXT と記録を置き、例外ハンドラの連なりへ配る。
    ///
    /// # 契約
    /// - 拒む: 共有の利用者データの例外、スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 例外のアドレスを EIP にした CONTEXT と記録を置いて連なりへ配る。どれも処理せず未処理の例外の関数も無ければ、例外を覚えてプロセスを例外の番号で終える @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる @test(an_unmappable_host_failure_stops_the_run)
    pub fn raise(&mut self, env: &mut Env<'_>, thread: ThreadId, exception: Exception) -> Result<(), End> {
        if let Detail::Access(touched) = exception.detail
            && (SHARED_FIRST..=SHARED_LAST).contains(&touched.addr)
        {
            return Err(End::Unsupported(Unsupported::SharedUserData(exception)));
        }
        if self.inside_wide(thread) {
            return self.dispatch_wide(env, thread, exception);
        }
        // x64 のコードの例外も、間にある 32 ビットの関数のハンドラには 32 ビットの形で配る。
        self.leave_wide(thread);
        self.deliver(env, thread, |state| dispatch::raise(state, exception))
    }

    /// 配送の一手 `step` でスレッドの状態を変え、その結果をカーネルに頼む。
    fn deliver(&mut self, env: &mut Env<'_>, thread: ThreadId, step: impl FnOnce(&mut dyn Delivering) -> Result<Outcome, Halt>) -> Result<(), End> {
        match step(&mut Thread { win: self, env, id: thread }).map_err(|halt| ended("EnumResource", halt))? {
            Outcome::Run => Ok(env.kernel.continue_thread(thread)?),
            Outcome::Raise(exception) => self.raise(env, thread, exception),
            // x64 のハンドラは関数の表にあるので、32 ビットの連なりの終わりでは終えない。
            Outcome::End(exception) if self.is_wide() => Err(End::Unsupported(Unsupported::WideException(exception))),
            Outcome::End(exception) => {
                self.core.exception = Some(exception);
                Ok(env.kernel.exit_process(self.core.process, ExitCode::new(u64::from(exception.code)))?)
            }
            Outcome::Fail { back: Back { ret, esp }, error } => {
                let reply = Ctx::<Kernel32>::new(self, env, At { thread, eip: ret }).fail(error, FALSE)?;
                self.reply(env, thread, Frame { ret, esp }, reply)
            }
        }
    }

    /// 関数が求めた配送 `request` を始める。`frame` は関数から呼び出し元へ戻る所。
    pub(in crate::win) fn seh(&mut self, env: &mut Env<'_>, thread: ThreadId, Frame { ret, esp }: Frame, request: Request) -> Result<(), End> {
        self.deliver(env, thread, |state| requested(state, Back { ret, esp }, request))
    }

    /// ハンドラか未処理の例外の関数が境界の入口 `gate` へ戻った。
    pub(in crate::win) fn exception_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32) -> Result<(), End> {
        self.deliver(env, thread, |state| exception_returned(state, gate))
    }

    /// ゲストが入れ子の登録のハンドラを直接呼んだ。
    pub(in crate::win) fn nested_called(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32, nested: Nested) -> Result<(), End> {
        self.deliver(env, thread, |state| nested_called(state, gate, nested))
    }

    /// ゲストが底のハンドラを直接呼んだ。
    pub(in crate::win) fn bottom_called(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32) -> Result<(), End> {
        self.deliver(env, thread, |state| bottom_called(state, gate))
    }

    /// ゲストが呼び返しの登録のハンドラを直接呼んだ。
    pub(in crate::win) fn guard_called(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32) -> Result<(), End> {
        self.deliver(env, thread, |state| guard_called(state, gate))
    }

    /// 呼び返しが普通に戻った: 登録 `reg` を連なりから外す。
    pub(in crate::win) fn guard_leave(&mut self, env: &mut Env<'_>, thread: ThreadId, reg: u32) -> Result<(), End> {
        self.chain(env, thread, |state| leave(state, reg))
    }

    /// 例外ハンドラの連なりの先頭 (FS:[0])。
    pub(in crate::win) fn exception_list(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<u32, End> {
        self.chain(env, thread, exception_list)
    }

    /// 例外ハンドラの連なりの先頭 (FS:[0]) を `head` にする。
    pub(in crate::win) fn set_exception_list(&mut self, env: &mut Env<'_>, thread: ThreadId, head: u32) -> Result<(), End> {
        self.chain(env, thread, |state| set_exception_list(state, head))
    }

    /// スレッドのスタックの範囲。
    pub(in crate::win::kernel32) fn stack_limits(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<Stack, End> {
        self.chain(env, thread, Stack::of)
    }

    /// スレッドの連なりかスタックを読み書きする。
    fn chain<T>(&mut self, env: &mut Env<'_>, thread: ThreadId, step: impl FnOnce(&mut dyn Delivering) -> Result<T, Halt>) -> Result<T, End> {
        step(&mut Thread { win: self, env, id: thread }).map_err(|halt| ended("例外ハンドラの連なり", halt))
    }
}
