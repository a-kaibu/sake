//! プロセスとスレッドとシステムの使った時間 (kernel32 の `GetProcessTimes`・`GetThreadTimes`・`GetSystemTimes`)。
//!
//! CPU の時間は、kome の時刻が進んだときに実行していたスレッドに付ける。Windows も時計の割り込みのときに走っていた
//! スレッドに付けるので、答えは割り込みの間隔 ([`TICK`]) の倍数になる (guest/cputime.golden)。sake の命令はどれも利用者の
//! 側で走るので、核の時間は 0 で、待っている間の CPU の時間はシステムの空きに入る。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::Instant;
use sake_core::end::Broken;
use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::clock::file_time;
use crate::counts::{Per, Since, Stepped, Times};
use crate::handles::Object;
use crate::thread::access::{Asking, QUERY_ANY, granted, own_access, thread_id};
use crate::thread::affinity::PROCESSORS;
use crate::thread::records::Lifespan;
use crate::thread::settings::calls::QUERY_ANY as PROCESS_QUERY_ANY;
use crate::ticks::performance_count;
use crate::word::{FALSE, TRUE};

/// 使った時間の関数の触る所。
pub trait Spent {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// ハンドル `handle` の指すもの。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// 呼んだスレッドの番号。
    ///
    /// # Errors
    /// 呼んだスレッドの状態が無い内部の障害。
    fn caller(&self) -> Result<u32, Halt>;

    /// 呼んだプロセスの時刻と使った時間。
    fn process_life(&self) -> Lifespan;

    /// 番号 `id` のスレッドの時刻と使った時間。
    fn thread_life(&self, id: u32) -> Option<Lifespan>;

    /// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
    fn busy_nanos(&self) -> u64;

    /// 今の時刻。
    fn now(&self) -> Instant;
}

/// 時計の割り込みの間隔 (100 ナノ秒の数、15.625 ミリ秒)。
const TICK: u64 = 156_250;

/// 100 ナノ秒の数 `ticks` を、過ぎた割り込みの分だけにしたもの。
///
/// # 契約
/// - 後: `ticks` から [`TICK`] で割った余りを引いた数 (`ticks` を超えず、[`TICK`] より離れない) @kani(charged_time)
const fn whole_ticks(ticks: u64) -> u64 {
    Stepped { ticks, step: TICK }.floor()
}

/// CPU の時間 `nanos` ナノ秒を、過ぎた割り込みの数の 100 ナノ秒で数えたもの。
///
/// # 契約
/// - 後: 100 ナノ秒の数の [`whole_ticks`] @test(sake::guests procthr::the_default_host_matches_windows)
const fn charged(nanos: u64) -> u64 {
    whole_ticks(Per { value: nanos, unit: 100 }.whole())
}

/// 始まりから `uptime` (100 ナノ秒の数) の間に、全てのプロセスが `user` ([`charged`] の数) を使ったシステムの、空き・核・利用者の時間。
///
/// # 契約
/// - 後: 空きは全ての CPU の時間から使った時間を引いた [`TICK`] の倍数、核は空きと同じ (空きを含むので)、利用者は `user` @kani(charged_time)
fn system(uptime: u64, user: u64) -> [u64; 3] {
    let whole = Times { value: whole_ticks(uptime), times: PROCESSORS.count_ones() }.total();
    let idle = Since { from: user, to: whole }.passed();
    [idle, idle, user]
}

/// 出力先 `outs` に、`life` の始まり・終わり・核の時間 (0)・利用者の時間を順に書いて TRUE。
fn write_life(mut guest: Guest<'_>, [created, exited, kernel, user]: [Va; 4], life: Lifespan) -> Result<Answer, Halt> {
    for (at, ticks) in [(created, life.created), (exited, life.exited), (kernel, 0), (user, charged(life.spent))] {
        guest.write(at, &file_time(ticks))?;
    }
    Ok(Answer::new(TRUE))
}

/// `GetProcessTimes(プロセス, 始まり, 終わり, 核, 利用者)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは扱わない使い方。書けない出力先はアクセス違反
/// - 後: 自分のプロセスの時刻と、全てのスレッドの使った時間を書いて TRUE。使えないハンドルと問う権利の無いハンドルはそのエラーで FALSE (書かない) @test(times_are_written_in_whole_ticks) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_process_times(state: &mut dyn Spent, (process, created, exited, kernel, user): (Handle, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let held = own_access(process, state.object(process)).map_err(|case| Halt::Refused(case.into()))?;
    if let Err(error) = held.and_then(|held| granted(held, PROCESS_QUERY_ANY)) {
        return Ok(Answer::fail(error, FALSE));
    }
    let life = state.process_life();
    write_life(state.guest(), [created, exited, kernel, user], life)
}

/// `GetThreadTimes(スレッド, 始まり, 終わり, 核, 利用者)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは扱わない使い方。スレッドの記録が無ければ内部の障害。書けない出力先はアクセス違反
/// - 後: スレッドの時刻 (終わっていなければ終わりは 0) と使った時間を書いて TRUE。使えないハンドルはそのエラーで FALSE (書かない) @test(times_are_written_in_whole_ticks) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_thread_times(state: &mut dyn Spent, (thread, created, exited, kernel, user): (Handle, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let asking = Asking { caller: state.caller()?, right: QUERY_ANY };
    let id = match thread_id(thread, state.object(thread), asking).map_err(|case| Halt::Refused(case.into()))? {
        Ok(id) => id,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let life = state.thread_life(id).ok_or(Halt::Broken(Broken::State("時間を読むスレッドの記録が無い")))?;
    write_life(state.guest(), [created, exited, kernel, user], life)
}

/// `GetSystemTimes(空き, 核, 利用者)`。
///
/// # 契約
/// - 拒む: 書けない出力先はアクセス違反
/// - 後: NULL でない出力先に空き・核・利用者の時間を順に書いて TRUE。最後のエラーは変えない @test(system_times_skip_null) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_system_times(state: &mut dyn Spent, (idle_out, kernel_out, user_out): (Va, Va, Va)) -> Result<Answer, Halt> {
    let [idle, kernel, user] = system(performance_count(state.now()), charged(state.busy_nanos()));
    let mut guest = state.guest();
    for (at, ticks) in [(idle_out, idle), (kernel_out, kernel), (user_out, user)] {
        if at.get() != 0 {
            guest.write(at, &file_time(ticks))?;
        }
    }
    Ok(Answer::new(TRUE))
}
