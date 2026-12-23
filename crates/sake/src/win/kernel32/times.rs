//! プロセスとスレッドとシステムの使った時間 (kernel32 の `GetProcessTimes`・`GetThreadTimes`・`GetSystemTimes`)。
//!
//! CPU の時間は、kome の時刻が進んだときに実行していたスレッドに付ける ([`crate::win::Windows::charge`])。Windows も時計の割り込みの
//! ときに走っていたスレッドに付けるので、答えは割り込みの間隔 ([`TICK`]) の倍数になる (guest/cputime.golden)。sake の命令は
//! どれも利用者の側で走るので、核の時間は 0 で、待っている間の CPU の時間はシステムの空きに入る。

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::Ctx;
use crate::win::records::Lifespan;
use crate::win::{Reply, state};

use super::affinity::PROCESSORS;
use super::clock::{file_time, performance_count};
use super::settings::own_process;
use super::{Kernel32, needs, priority, settings};

/// 時間の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetProcessTimes", get_process_times),
    api!(Kernel32, "GetSystemTimes", get_system_times),
    api!(Kernel32, "GetThreadTimes", get_thread_times),
];

/// 時計の割り込みの間隔 (100 ナノ秒の数、15.625 ミリ秒)。
const TICK: u64 = 156_250;

/// 100 ナノ秒の数 `ticks` を、過ぎた割り込みの分だけにしたもの。
///
/// # 契約
/// - 後: `ticks` から [`TICK`] で割った余りを引いた数 (`ticks` を超えず、[`TICK`] より離れない) @kani(charged_time)
///
/// 篩型で絞らない: 時間はどの値でも
#[flux_rs::spec(fn(u64) -> u64)]
const fn whole_ticks(ticks: u64) -> u64 {
    ticks.saturating_sub(ticks % TICK)
}

/// CPU の時間 `nanos` ナノ秒を、過ぎた割り込みの数の 100 ナノ秒で数えたもの。
///
/// # 契約
/// - 後: 100 ナノ秒の数の [`whole_ticks`] @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時間はどの値でも
#[flux_rs::spec(fn(u64) -> u64)]
const fn charged(nanos: u64) -> u64 {
    whole_ticks(nanos / 100)
}

/// 始まりから `uptime` (100 ナノ秒の数) の間に、全てのプロセスが `user` ([`charged`] の数) を使ったシステムの、空き・核・利用者の時間。
///
/// # 契約
/// - 後: 空きは全ての CPU の時間から使った時間を引いた [`TICK`] の倍数、核は空きと同じ (空きを含むので)、利用者は `user` @kani(charged_time)
///
/// 篩型で絞らない: 時間はどの値でも (引き算と掛け算は端で止まる)
#[flux_rs::spec(fn(u64, u64) -> [u64; 3])]
fn system(uptime: u64, user: u64) -> [u64; 3] {
    let whole = whole_ticks(uptime).saturating_mul(u64::from(PROCESSORS.count_ones()));
    let idle = whole.saturating_sub(user);
    [idle, idle, user]
}

/// 出力先 `outs` に、`life` の始まり・終わり・核の時間 (0)・利用者の時間を順に書いて TRUE。
///
/// # 契約
/// - 拒む: 書けない出力先はアクセス違反の返事
/// - 後: 四つの出力先に時刻と時間を書く @test(sake::guests procthr::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の出力先に書けずに止まる
///
/// 篩型で絞らない: 番地と時刻はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, [Va; 4], Lifespan) -> Result<Reply, End>)]
fn write_life(ctx: &mut Ctx<'_, '_, Kernel32>, [created, exited, kernel, user]: [Va; 4], life: Lifespan) -> Result<Reply, End> {
    for (at, ticks) in [(created, life.created), (exited, life.exited), (kernel, 0), (user, charged(life.spent))] {
        if let Err(reply) = ctx.write_or_raise(at, &file_time(ticks))? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// `GetProcessTimes(プロセス, 始まり, 終わり, 核, 利用者)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`。書けない出力先はアクセス違反の返事
/// - 後: 自分のプロセスの時刻と、全てのスレッドの使った時間を書いて TRUE。使えないハンドルは [`own_process`] のエラーで FALSE (書かない) @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の出力先に書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_process_times(ctx: &mut Ctx<'_, '_, Kernel32>, (process, created, exited, kernel, user): (u32, Va, Va, Va, Va)) -> Result<Reply, End> {
    if let Err(error) = own_process(ctx, "GetProcessTimes", process, settings::QUERY_ANY)? {
        return ctx.fail(error, FALSE);
    }
    let life = ctx.core().records.process_life();
    write_life(ctx, [created, exited, kernel, user], life)
}

/// `GetThreadTimes(スレッド, 始まり, 終わり, 核, 利用者)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは `Unsupported`。スレッドの記録が無ければ `End`。書けない出力先はアクセス違反の返事
/// - 後: スレッドの時刻 (終わっていなければ終わりは 0) と使った時間を書いて TRUE。使えないハンドルは [`priority::thread_id`] のエラーで FALSE (書かない) @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の出力先に書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_thread_times(ctx: &mut Ctx<'_, '_, Kernel32>, (thread, created, exited, kernel, user): (u32, Va, Va, Va, Va)) -> Result<Reply, End> {
    let id = match priority::thread_id(ctx, "GetThreadTimes", thread, priority::QUERY_ANY)? {
        Ok(id) => id,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let life = ctx.core().records.life(id).ok_or(state("時間を読むスレッドの記録が無い"))?;
    write_life(ctx, [created, exited, kernel, user], life)
}

/// `GetSystemTimes(空き, 核, 利用者)`。
///
/// # 契約
/// - 拒む: 書けない出力先はアクセス違反の返事
/// - 後: NULL でない出力先に [`system`] の時間を順に書いて TRUE。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の出力先に書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn get_system_times(ctx: &mut Ctx<'_, '_, Kernel32>, (idle_out, kernel_out, user_out): (Va, Va, Va)) -> Result<Reply, End> {
    let [idle, kernel, user] = system(performance_count(ctx.now()), charged(needs::busy_nanos(ctx)));
    for (at, ticks) in [(idle_out, idle), (kernel_out, kernel), (user_out, user)] {
        if at.get() != 0
            && let Err(reply) = ctx.write_or_raise(at, &file_time(ticks))?
        {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
