//! kernel32 の条件変数 (`InitializeConditionVariable`・`WakeConditionVariable`・`WakeAllConditionVariable`)。
//!
//! Windows 実機で測った規則 (guest/sysmisc.golden の condvar.*): 変数の 4 バイトを 0 (CONDITION_VARIABLE_INIT) にする。
//! 4 の倍数でない番地も同じ。前後は変えず、最後のエラーも変えない。待つものの無い (0 の) 変数を起こしても 0 のままで、
//! 最後のエラーは変えない (condvar.wake・condvar.wake_all)。sake は待つ関数 (SleepConditionVariableCS など) を持たないので、
//! 0 でない変数は待つスレッドの列で、起こすことは扱わない。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 条件変数の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "InitializeConditionVariable", initialize_condition_variable),
    api!(Kernel32, "WakeConditionVariable", wake_condition_variable),
    api!(Kernel32, "WakeAllConditionVariable", wake_all_condition_variable),
];

/// 待つものの無い条件変数 (CONDITION_VARIABLE_INIT)。
///
/// # 契約
/// - 後: 待つスレッドを指さない 4 バイトの 0 (guest/sysmisc.golden の condvar.*) @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(condition_variable_init)
#[flux_rs::sig(fn() -> [u8; 4])]
const fn idle_condition() -> [u8; 4] {
    0u32.to_le_bytes()
}

/// `InitializeConditionVariable(変数)`。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 変数の 4 バイトを 0 にする (前後は変えない)。4 の倍数でない番地も同じ。最後のエラーは変えない (guest/sysmisc.golden の condvar.aligned・condvar.off1) @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn initialize_condition_variable(ctx: &mut Ctx<'_, '_, Kernel32>, (variable,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    if let Err(reply) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(variable), &idle_condition()).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// 待つものの無い条件変数を起こす (WakeConditionVariable・WakeAllConditionVariable で同じ)。
///
/// # 契約
/// - 拒む: 読めなければアクセス違反の返事。0 でない (待つスレッドの列を指す) 変数は `api` の `Unsupported`
/// - 後: 0 の変数は何も変えずに戻る。最後のエラーは変えない (guest/sysmisc.golden の condvar.wake・condvar.wake_all) @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Reply, End>)]
fn wake_idle(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, variable: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let value = match abi::read_value::<[u8; 4]>(ctx.process(), ctx.env(), Va::new(variable)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if value != idle_condition() {
        return Err(unsupported(api, Kernel32Case::WaitingConditionVariable));
    }
    Ok(Reply::Return(0))
}

/// `WakeConditionVariable(変数)`。
///
/// # 契約
/// - 拒む: [`wake_idle`] と同じ
/// - 後: [`wake_idle`] と同じ @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn wake_condition_variable(ctx: &mut Ctx<'_, '_, Kernel32>, (variable,): (u32,)) -> Result<Reply, End> {
    wake_idle(ctx, "WakeConditionVariable", variable)
}

/// `WakeAllConditionVariable(変数)`。
///
/// # 契約
/// - 拒む: [`wake_idle`] と同じ
/// - 後: [`wake_idle`] と同じ @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn wake_all_condition_variable(ctx: &mut Ctx<'_, '_, Kernel32>, (variable,): (u32,)) -> Result<Reply, End> {
    wake_idle(ctx, "WakeAllConditionVariable", variable)
}

#[cfg(kani)]
mod proofs;
