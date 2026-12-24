//! 他のスレッドを止める・状態を読む (kernel32 の `SuspendThread`・`GetThreadContext`)。`ResumeThread` は [`super::priority`]。
//!
//! Windows 実機 (808、guest/suspend.golden) で測った規則:
//! - SuspendThread は前の停止の数を返して一つ増やす。数が 127 なら 0xFFFFFFFF と ERROR_SIGNAL_REFUSED、終わったスレッドは
//!   ERROR_ACCESS_DENIED、NULL とスレッドでないハンドルは ERROR_INVALID_HANDLE。成功は最後のエラーを変えない。
//! - 待っているスレッドを止めると、待ちが解けても再開するまで進まない。
//! - 自分を止めたスレッドは、再開されてから 0 で返る。
//! - GetThreadContext は旗の部分だけを書き、旗に CONTEXT_i386 (0x10000) を足す (足りない旗でも読める)。まだ動いていないスレッドは、
//!   EIP がシステムの中、EAX が開始関数、EBX が引数、他の汎用レジスタが 0。API の中のスレッドは EIP がシステムの中で、ESP が
//!   呼んだ所のすぐ下。拡張の部分は XMM7 までを書く。CONTEXT_XSTATE は ERROR_INVALID_PARAMETER。終わったスレッドは ERROR_GEN_FAILURE、NULL とスレッドでないハンドルは ERROR_INVALID_HANDLE。

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use crate::win::abi::{self, Guest};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::Handle;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::priority::{Aimed, SUSPEND_RESUME, aimed};
use crate::win::kernel32::seh::context::{CONTEXT_I386, encode, part};
use crate::win::{Reply, state};

/// 他のスレッドを止める関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetThreadContext", typed get_thread_context),
    api!(Kernel32, "SuspendThread", typed suspend_thread),
];

/// 停止の数の上限 (MAXIMUM_SUSPEND_COUNT)。
const MOST: u32 = 127;
/// ContextFlags の CONTEXT_XSTATE の部分 (この大きさの CONTEXT には欄が無い)。
const XSTATE: u32 = 0x40;
/// CONTEXT を読む権利 (THREAD_GET_CONTEXT)。
const GET_CONTEXT: u32 = 0x8;
/// SuspendThread の失敗の値。
const FAILED: u32 = u32::MAX;

/// 前の停止の数 `previous` のスレッドを、もう一度止められるか。
///
/// # 契約
/// - 後: 上限 127 に足りなければ真 (guest/suspend.golden の most.last・most.over) @kani(suspend_limit)
///
/// 篩型で絞らない: 数はどの値でも (上限と比べるだけ)
const fn below_limit(previous: u32) -> bool {
    previous < MOST
}

/// `SuspendThread(スレッド)`。
///
/// # 契約
/// - 拒む: 現在のプロセスの疑似ハンドル、レジストリのキーなどのハンドルは `Unsupported`。kome の失敗なら `End`
/// - 後: 前の停止の数を返して一つ増やし、最後のエラーを変えない (呼んだスレッド自身なら、再開されてから返る)。数が 127 なら ERROR_SIGNAL_REFUSED、終わったスレッドと THREAD_SUSPEND_RESUME の無いハンドルは ERROR_ACCESS_DENIED、スレッドでないハンドルは ERROR_INVALID_HANDLE で 0xFFFFFFFF @test(sake::guests suspend::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn suspend_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    const API: &str = "SuspendThread";
    match aimed(ctx, API, handle.0, SUSPEND_RESUME)? {
        Aimed::Live(thread) => {
            if !below_limit(ctx.env().kernel.suspend_count(thread)?) {
                return ctx.fail(WinError::SIGNAL_REFUSED, FAILED);
            }
            Ok(Reply::Return(ctx.env().kernel.suspend_thread(thread)?))
        }
        Aimed::Exited | Aimed::Forbidden => ctx.fail(WinError::ACCESS_DENIED, FAILED),
        Aimed::NotThread => ctx.fail(WinError::INVALID_HANDLE, FAILED),
    }
}

/// `GetThreadContext(スレッド, CONTEXT)`。
///
/// # 契約
/// - 拒む: 旗を読めないか書けない CONTEXT、[`part`] の測っていない旗、止まっていない他のスレッド (測っていない)、現在のプロセスの疑似ハンドルとレジストリのキーなどのハンドルは `Unsupported`
/// - 後: 旗の部分の欄と、CONTEXT_i386 を足した旗を書いて TRUE で、最後のエラーを変えない。CONTEXT_XSTATE の旗は ERROR_INVALID_PARAMETER、終わったスレッドは ERROR_GEN_FAILURE、THREAD_GET_CONTEXT の無いハンドルは ERROR_ACCESS_DENIED、スレッドでないハンドルは ERROR_INVALID_HANDLE で FALSE (何も書かない) @test(sake::guests suspend::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_thread_context(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, context): (Handle, Va)) -> Result<Reply, End> {
    const API: &str = "GetThreadContext";
    let thread = match aimed(ctx, API, handle.0, GET_CONTEXT)? {
        Aimed::Live(thread) => thread,
        Aimed::Exited => return ctx.fail(WinError::GEN_FAILURE, FALSE),
        Aimed::Forbidden => return ctx.fail(WinError::ACCESS_DENIED, FALSE),
        Aimed::NotThread => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
    };
    if handle.0 != CURRENT_THREAD && thread != ctx.thread() && ctx.env().kernel.suspend_count(thread)? == 0 {
        return Err(unsupported(API, Kernel32Case::ContextOfRunningThread));
    }
    let flags = abi::read_value::<u32>(ctx.process(), ctx.env(), context).or_unsupported(API, Kernel32Case::UnreadablePlace)?;
    if flags & XSTATE != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let entry = ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?;
    let seen = entry.seen();
    let whole = encode(&seen, seen.eip);
    let mut pieces = vec![(0, (flags | CONTEXT_I386).to_le_bytes().to_vec())];
    for bit in 0..32u32 {
        let asked = 1u32.wrapping_shl(bit);
        if flags & asked == 0 || asked == CONTEXT_I386 {
            continue;
        }
        let (from, to) = part(asked).ok_or(unsupported(API, Kernel32Case::ContextPartUnmeasured))?;
        let fields = whole.get(from..to).ok_or(state("CONTEXT の部分の範囲"))?;
        pieces.push((u32::try_from(from).map_err(|_| state("CONTEXT の部分の位置"))?, fields.to_vec()));
    }
    for (at, bytes) in pieces {
        abi::write_bytes(ctx.process(), ctx.env(), context.wrapping_add(at), &bytes).or_unsupported(API, Kernel32Case::UnwritablePlace)?;
    }
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
