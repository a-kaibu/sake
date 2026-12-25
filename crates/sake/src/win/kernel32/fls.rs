//! ファイバーごとの記憶域 (kernel32 の `FlsAlloc`・`FlsGetValue`・`FlsSetValue`・`FlsFree`)。Visual C++ 2005
//! 以降の C の実行時は起動で後始末の関数つきの番号を取り、スレッドごとの欄を置く。
//!
//! Windows 実機で測った決まり (guest/fls.golden・guest/flsorder.golden):
//! - 番号は 1 から 4079 まで (4079 個)。新しい番号は、使っている番号の最も大きいものの次 (使っていなければ 1)。
//!   放した小さい番号は、それより大きい番号を使っている間は渡さない。尽きれば FLS_OUT_OF_INDEXES と
//!   ERROR_NOT_ENOUGH_MEMORY。番号を取っても、スレッドに残った前の値は消さない。
//! - スレッドの欄は、そのスレッドが初めて `FlsSetValue` したときに作る。欄の無いスレッドの `FlsGetValue` は
//!   0 と ERROR_INVALID_PARAMETER。欄があれば、番号を使っているかに関わらず値を返して最後のエラーを 0 にする。
//! - `FlsSetValue` は番号を使っているかを確かめずに置く。範囲の外は ERROR_INVALID_PARAMETER。
//! - `FlsFree` は使っていない番号なら ERROR_INVALID_PARAMETER で FALSE。使っていれば全てのスレッドのその番号の
//!   値を消し、後始末の関数があれば 0 でない値ごとに呼んだスレッドの上で呼んでから TRUE。
//!
//! 値は番地の幅で持つ: x64 の C の実行時は、作りかけの印に幅いっぱいの -1 を置く (guest/x64fls.golden)。

use sake_save::Save;
use std::collections::BTreeMap;

use crate::end::End;
use crate::win::leaf::Loans;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::guest::Va;
use crate::win::args::{WideHigh, WideLow};
use crate::win::callback::{Arg, Callback, Ending, FlsCleanup, FlsDone, Then};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::{Ctx, FromArg};
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::{Env, Reply, Windows};
use kome::ThreadId;

/// ファイバーごとの記憶域の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "FlsAlloc", fls_alloc),
    api!(Kernel32, "FlsGetValue", fls_get_value),
    api!(Kernel32, "FlsGetValue2", fls_get_value2),
    api!(Kernel32, "FlsSetValue", fls_set_value),
    api!(Kernel32, "FlsFree", fls_free),
];

/// 番号の上限 (FLS_MAXIMUM_AVAILABLE、これより小さい番号を使う)。
const LIMIT: u32 = 4080;
/// `FlsAlloc` の失敗 (FLS_OUT_OF_INDEXES)。
const OUT_OF_INDEXES: u32 = 0xFFFF_FFFF;

/// FLS の番号 (1 から 4079)。値は [`Index::of`] からだけ作る。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent, valid = |index: &Index| (1..LIMIT).contains(&index.0))]
pub(in crate::win) struct Index(u32);

impl Index {
    /// ゲストの番号を範囲で確かめる。
    ///
    /// # 契約
    /// - 拒む: 0 は `Ok(None)` でなく扱わない使い方 (Windows で測っていない)、4080 以上は `Ok(None)`
    /// - 後: 1 から 4079 なら番号 @kani(fls_index_rules)
    ///
    /// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる (範囲の外は None)
    fn of(api: &'static str, raw: u32) -> Result<Option<Index>, End> {
        match raw {
            0 => Err(unsupported(api, Kernel32Case::FlsIndexZero)),
            1..LIMIT => Ok(Some(Index(raw))),
            _ => Ok(None),
        }
    }
}

/// ゲストが渡した番号 (確かめる前)。
pub(in crate::win) struct Raw(u32);


impl FromArg for Raw {
    /// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる
    fn from_arg(raw: u32) -> Self {
        Raw(raw)
    }
}

/// 一つのスレッドかファイバーの欄。
#[derive(Debug, Save)]
struct Slots {
    /// 欄を作った順 (FlsFree の後始末の順)。
    #[save(1)]
    born: u64,
    /// 0 でない値。
    #[save(2)]
    values: BTreeMap<Index, u64>,
}

/// 番号と、スレッドごとの値。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Fls {
    /// 使っている番号と後始末の関数 (0 は無し)。
    #[save(1)]
    used: BTreeMap<Index, u32>,
    /// 欄のあるスレッドと、その欄 (ファイバーなら今のファイバーのもの)。
    #[save(2)]
    values: BTreeMap<ThreadId, Slots>,
    /// 眠っているファイバー (記録の番地) の欄。
    #[save(3)]
    asleep: BTreeMap<u32, Slots>,
    /// 次に作る欄の順。
    #[save(4)]
    next: u64,
}

impl Fls {
    /// スレッド `thread` の欄を外す (後始末を呼ばずに終わったスレッド)。
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) {
        self.values.remove(&thread);
    }

    /// スレッド `thread` が終わるときに呼ぶ後始末 (番号の順の、関数と値)。スレッドの欄を外す。
    pub(in crate::win) fn thread_ends(&mut self, thread: ThreadId) -> Vec<FlsCleanup> {
        self.values.remove(&thread).map_or(Vec::new(), |slots| self.cleanups_of(slots.values))
    }

    /// 眠っているファイバー `record` を消すときに呼ぶ後始末 (番号の順の、関数と値)。ファイバーの欄を外す。
    ///
    /// # 契約
    /// - 後: 使っている番号のうち後始末の関数があり 0 でない値の、関数と値を番号の順に。ファイバーの欄は無くなる @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Fls, u32) -> Vec<FlsCleanup>)]
    pub(in crate::win) fn fiber_ends(&mut self, record: u32) -> Vec<FlsCleanup> {
        self.asleep.remove(&record).map_or(Vec::new(), |slots| self.cleanups_of(slots.values))
    }

    /// スレッド `thread` の欄を眠るファイバー `from` のものにし、`to` の欄をスレッドのものにする。
    ///
    /// # 契約
    /// - 後: スレッドの欄は `to` の眠っていた欄 (無ければ欄なし)、`from` の欄は前のスレッドの欄 @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Fls, ThreadId, u32, u32))]
    pub(in crate::win) fn switch(&mut self, thread: ThreadId, from: u32, to: u32) {
        if let Some(values) = self.values.remove(&thread) {
            self.asleep.insert(from, values);
        }
        if let Some(values) = self.asleep.remove(&to) {
            self.values.insert(thread, values);
        }
    }

    /// スレッド `thread` の欄 (無ければ作る) の番号 `index` に値を置く。
    ///
    /// # 契約
    /// - 後: 番号を読めば `value`。新しく作った欄は前のどの欄より後の順を持つ @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はゲストの値で、u64 の全ての値をとる
    #[flux_rs::spec(fn(&mut Fls, ThreadId, Index, u64))]
    fn set(&mut self, thread: ThreadId, index: Index, value: u64) {
        let slots = self.values.entry(thread).or_insert_with(|| {
            let born = self.next;
            self.next = born.saturating_add(1);
            Slots { born, values: BTreeMap::new() }
        });
        store(&mut slots.values, index, value);
    }

    /// 全ての欄から番号 `index` の値を外す。
    ///
    /// # 契約
    /// - 後: どの欄にも番号の値は無く、外した 0 でない値を欄を作った順に返す @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はゲストの値で、u64 の全ての値をとる
    #[flux_rs::spec(fn(&mut Fls, Index) -> Vec<u64>)]
    fn take_all(&mut self, index: Index) -> Vec<u64> {
        let mut taken: Vec<(u64, u64)> = self.values.values_mut().chain(self.asleep.values_mut()).filter_map(|slots| slots.values.remove(&index).map(|value| (slots.born, value))).collect();
        taken.sort_unstable();
        taken.into_iter().map(|(_, value)| value).collect()
    }

    /// 欄 `values` の後始末 (番号の順の、関数と値)。
    ///
    /// # 契約
    /// - 後: 使っている番号のうち後始末の関数があり 0 でない値の、関数と値を番号の順に @test(sake::guests flsexit::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はゲストの値で、u64 の全ての値をとる
    fn cleanups_of(&self, values: BTreeMap<Index, u64>) -> Vec<FlsCleanup> {
        values.into_iter().filter_map(|(index, value)| self.used.get(&index).filter(|function| **function != 0).map(|function| FlsCleanup { function: *function, value })).collect()
    }
}

/// 後始末の関数を順に呼ぶ答え。全て呼んだら `done` へ進む。
pub(in crate::win) fn cleanups(mut pending: Vec<FlsCleanup>, done: FlsDone) -> Option<Reply> {
    if pending.is_empty() {
        return None;
    }
    let FlsCleanup { function, value } = pending.remove(0);
    Some(Reply::Call(Callback { target: function, args: vec![Arg::Pointer(value)], then: Then::Fls { pending, done } }))
}

/// # 契約
/// - 拒む: 番号が上限に着いた後に小さい空きがある (Windows で測っていない) なら `End`、最後のエラーを書けなければ `End`
/// - 後: 使っている最も大きい番号の次 (無ければ 1) を使うことにして返す。上限を超えれば NOT_ENOUGH_MEMORY で FLS_OUT_OF_INDEXES。最後のエラーは成功なら変えない @test(sake::guests flsorder::the_default_host_matches_windows) @test(sake::guests fls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn fls_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (callback,): (Va,)) -> Result<Reply, End> {
    let top = ctx.dll().fls.used.keys().next_back().map_or(0, |index| index.0);
    let Some(next) = next_index(top) else {
        if (1..LIMIT).any(|raw| !ctx.dll().fls.used.contains_key(&Index(raw))) {
            return Err(unsupported("FlsAlloc", Kernel32Case::FlsReuseAfterTop));
        }
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, OUT_OF_INDEXES);
    };
    ctx.dll_mut().fls.used.insert(next, callback.get());
    Ok(Reply::Return(next.0))
}

/// 使っている最も大きい番号 `top` (無ければ 0) の次の番号。
///
/// # 契約
/// - 拒む: 上限に着いていれば `None`
/// - 後: `top` + 1 が上限より小さければその番号、そうでなければ `None` @kani(fls_index_rules)
///
/// 篩型で絞らない: `top` は使っている番号 (0 から 4079) で、範囲は `Index` の作り方が守る
const fn next_index(top: u32) -> Option<Index> {
    match top.checked_add(1) {
        Some(next) if next < LIMIT => Some(Index(next)),
        _ => None,
    }
}

/// スレッドの欄 `values` の番号 `index` に値を置く (0 は欄から外す: 読めば 0)。
///
/// # 契約
/// - 後: `index` を読めば `value`。他の番号は変えない @test(sake::guests fls::the_default_host_matches_windows)
/// - 変える: values
///
/// 篩型で絞らない: 値はゲストの値で、u64 の全ての値をとる
#[flux_rs::sig(fn(&mut BTreeMap<Index, u64>, Index, u64))]
fn store(values: &mut BTreeMap<Index, u64>, index: Index, value: u64) {
    if value == 0 {
        values.remove(&index);
    } else {
        values.insert(index, value);
    }
}

/// スレッドの欄 `values` の番号 `index` の値 (置いていなければ 0)。
///
/// # 契約
/// - 後: 置いた値か 0 @test(sake::guests fls::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はゲストの値で、u64 の全ての値をとる
fn slot(values: &BTreeMap<Index, u64>, index: Index) -> u64 {
    values.get(&index).copied().unwrap_or(0)
}

/// 呼んだスレッドの番号 `raw` の値を読む。
///
/// # 契約
/// - 拒む: 番号 0 (Windows で測っていない) と最後のエラーを書けなければ `End`
/// - 後: 範囲の外か、呼んだスレッドに欄が無ければ最後のエラーを INVALID_PARAMETER にして 0。そうでなければ最後のエラーを 0 にして値 @test(sake::guests fls::the_default_host_matches_windows) @test(sake::guests x64fls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 値はゲストの値で、u64 の全ての値をとる
fn load(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, raw: u32) -> Result<u64, End> {
    let found = peek(ctx, api, raw)?;
    ctx.set_last_error(if found.is_some() { WinError::SUCCESS } else { WinError::INVALID_PARAMETER })?;
    Ok(found.unwrap_or(0))
}

/// 呼んだスレッドの番号 `raw` の値。番号が範囲の外か、呼んだスレッドに欄が無ければ `None`。最後のエラーは変えない。
fn peek(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, raw: u32) -> Result<Option<u64>, End> {
    let thread = ctx.thread();
    Ok(Index::of(api, raw)?.and_then(|index| ctx.dll().fls.values.get(&thread).map(|slots| slot(&slots.values, index))))
}

/// 呼んだスレッドの番号 `raw` に値を置く。
///
/// # 契約
/// - 拒む: 番号 0 (Windows で測っていない) と最後のエラーを書けなければ `End`
/// - 後: 範囲の外なら INVALID_PARAMETER で FALSE。そうでなければ (番号を使っているかに関わらず) 呼んだスレッドの欄を作って値を置き TRUE。最後のエラーは成功なら変えない @test(sake::guests fls::the_default_host_matches_windows) @test(sake::guests x64fls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 値はゲストの値で、u64 の全ての値をとる
fn put(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, raw: u32, value: u64) -> Result<Reply, End> {
    let Some(index) = Index::of(api, raw)? else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let thread = ctx.thread();
    ctx.dll_mut().fls.set(thread, index, value);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`load`] の拒むもの
/// - 後: 値の下の 32 ビット (32 ビットのプログラムの値はそれで全て) @test(sake::guests fls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn fls_get_value(ctx: &mut Ctx<'_, '_, Kernel32>, (Raw(raw),): (Raw,)) -> Result<Reply, End> {
    let (low, _) = crate::win::calls::return_words_64(load(ctx, "FlsGetValue", raw)?);
    Ok(Reply::Return(low))
}

/// # 契約
/// - 拒む: [`put`] の拒むもの
/// - 後: [`put`] の結果 @test(sake::guests fls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn fls_set_value(ctx: &mut Ctx<'_, '_, Kernel32>, (Raw(raw), value): (Raw, Va)) -> Result<Reply, End> {
    put(ctx, "FlsSetValue", raw, u64::from(value.get()))
}

/// 最後のエラーを変えない [`fls_get_value`]。
fn fls_get_value2(ctx: &mut Ctx<'_, '_, Kernel32>, (Raw(raw),): (Raw,)) -> Result<Reply, End> {
    let (low, _) = crate::win::calls::return_words_64(peek(ctx, "FlsGetValue2", raw)?.unwrap_or(0));
    Ok(Reply::Return(low))
}

/// `FlsPeek(index)`: x64 のプログラムの FlsGetValue2。
pub(in crate::win) fn fls_peek(ctx: &mut Ctx<'_, '_, Kernel32>, (Raw(raw),): (Raw,)) -> Result<Reply, End> {
    Ok(Reply::Return64(peek(ctx, "FlsGetValue2", raw)?.unwrap_or(0)))
}

/// `FlsLoad(index)`: x64 のプログラムの FlsGetValue。
///
/// # 契約
/// - 拒む: [`load`] の拒むもの
/// - 後: 64 ビットの値 @test(sake::guests x64fls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(in crate::win) fn fls_load(ctx: &mut Ctx<'_, '_, Kernel32>, (Raw(raw),): (Raw,)) -> Result<Reply, End> {
    Ok(Reply::Return64(load(ctx, "FlsGetValue", raw)?))
}

/// `FlsStore(index, value)`: x64 のプログラムの FlsSetValue。値は 64 ビット。
///
/// # 契約
/// - 拒む: [`put`] の拒むもの
/// - 後: [`put`] の結果 @test(sake::guests x64fls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号と値はゲストの値で、u32 の全ての値をとる
pub(in crate::win) fn fls_store(ctx: &mut Ctx<'_, '_, Kernel32>, (Raw(raw), WideLow(low), WideHigh(high)): (Raw, WideLow, WideHigh)) -> Result<Reply, End> {
    put(ctx, "FlsSetValue", raw, sake_kernel32_core::files::seek::join(low, high))
}

/// # 契約
/// - 拒む: 番号 0 (Windows で測っていない) と最後のエラーを書けなければ `End`
/// - 後: 使っていない番号なら INVALID_PARAMETER で FALSE。使っていれば放し、全てのスレッドのその番号の値を消し、後始末の関数があれば 0 でない値ごとに (欄を作った順に) 呼んだスレッドの上で呼んでから TRUE。最後のエラーは成功なら変えない @test(sake::guests fls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn fls_free(ctx: &mut Ctx<'_, '_, Kernel32>, (Raw(raw),): (Raw,)) -> Result<Reply, End> {
    let Some(index) = Index::of("FlsFree", raw)? else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let fls = &mut ctx.dll_mut().fls;
    let Some(callback) = fls.used.remove(&index) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let values = fls.take_all(index);
    if callback == 0 {
        return Ok(Reply::Return(TRUE));
    }
    Ok(cleanups(values.into_iter().map(|value| FlsCleanup { function: callback, value }).collect(), FlsDone::Return(TRUE)).unwrap_or(Reply::Return(TRUE)))
}

/// 後始末の関数が戻った。残りを呼び、呼び終えたら `done` へ進む。
///
/// # 契約
/// - 拒む: スレッドかプロセスの終わりの続きの拒むもの
/// - 後: 残りがあれば次を呼ぶ答え。無ければ `done` の答え (値を返す・スレッドの知らせと終わり・プロセスの知らせと終わり) @test(sake::guests fls::the_default_host_matches_windows) @test(sake::guests flsexit::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 終える途中で止まる
pub(in crate::win) fn returned(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId, pending: Vec<FlsCleanup>, done: FlsDone) -> Result<Reply, End> {
    if let Some(reply) = cleanups(pending, done) {
        return Ok(reply);
    }
    match done {
        FlsDone::Return(value) => Ok(Reply::Return(value)),
        FlsDone::Fiber(record) => {
            let at = crate::win::api::At { thread, eip: 0 };
            super::fiber::release(&mut Ctx::new(win, env, at), record)
        }
        FlsDone::End(Ending::Thread(code)) => win.end_cleaned(loans, env, thread, code),
        FlsDone::End(ending @ Ending::Process(_)) => win.detach(loans, env, thread, ending),
    }
}

#[cfg(kani)]
mod proofs;
