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

use sake::win::portable::CodeAt;
use sake::end::End;
use sake::win::api::{unsupported, Api, FALSE, TRUE, api};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::{FromArg, Ctx};
use sake_kernel32_core::thread::fls::{Index, Named, Exhausted};
use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{WideHigh, WideLow};
use sake::win::callback::FlsDone;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::Reply;
use sake_kernel32_core::files::seek::{Halves, join};
use sake::win::kernel32::fls::{cleanups, listed};

/// ファイバーごとの記憶域の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "FlsAlloc", portable fls_alloc),
    api!(Kernel32, "FlsGetValue", fls_get_value),
    api!(Kernel32, "FlsGetValue2", fls_get_value2),
    api!(Kernel32, "FlsSetValue", fls_set_value),
    api!(Kernel32, "FlsFree", portable fls_free),
];

/// `FlsAlloc` の失敗 (FLS_OUT_OF_INDEXES)。
const OUT_OF_INDEXES: u32 = 0xFFFF_FFFF;

/// # 契約
/// - 拒む: 番号が上限に着いた後に小さい空きがある (Windows で測っていない) なら `End`、最後のエラーを書けなければ `End`
/// - 後: 使っている最も大きい番号の次 (無ければ 1) を使うことにして返す。上限を超えれば NOT_ENOUGH_MEMORY で FLS_OUT_OF_INDEXES。最後のエラーは成功なら変えない @test(sake::guests flsorder::the_default_host_matches_windows) @test(sake::guests fls::the_default_host_matches_windows)
fn fls_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (callback,): (CodeAt,)) -> Result<Reply, End> {
    let callback = callback.at();
    match ctx.dll_mut().fls.alloc(callback.get()) {
        Ok(index) => Ok(Reply::Return(index.get())),
        Err(Exhausted::ReuseAfterTop) => Err(unsupported("FlsAlloc", Kernel32Case::FlsReuseAfterTop)),
        Err(Exhausted::Full) => ctx.fail(WinError::NOT_ENOUGH_MEMORY, OUT_OF_INDEXES),
    }
}

/// # 契約
/// - 拒む: [`load`] の拒むもの
/// - 後: 値の下の 32 ビット (32 ビットのプログラムの値はそれで全て) @test(sake::guests fls::the_default_host_matches_windows)
fn fls_get_value(ctx: &mut Ctx<'_, '_, Kernel32>, (raw,): (Raw,)) -> Result<Reply, End> {
    let (low, _) = sake::win::ticks::return_words_64(load(ctx, "FlsGetValue", raw.get())?);
    Ok(Reply::Return(low))
}

/// # 契約
/// - 拒む: [`put`] の拒むもの
/// - 後: [`put`] の結果 @test(sake::guests fls::the_default_host_matches_windows)
fn fls_set_value(ctx: &mut Ctx<'_, '_, Kernel32>, (raw, value): (Raw, Va)) -> Result<Reply, End> {
    put(ctx, "FlsSetValue", raw.get(), u64::from(value.get()))
}

/// 最後のエラーを変えない [`fls_get_value`]。
fn fls_get_value2(ctx: &mut Ctx<'_, '_, Kernel32>, (raw,): (Raw,)) -> Result<Reply, End> {
    let (low, _) = sake::win::ticks::return_words_64(peek(ctx, "FlsGetValue2", raw.get())?.absent(Absent::NotFound, 0));
    Ok(Reply::Return(low))
}

/// # 契約
/// - 拒む: 番号 0 (Windows で測っていない) と最後のエラーを書けなければ `End`
/// - 後: 使っていない番号なら INVALID_PARAMETER で FALSE。使っていれば放し、全てのスレッドのその番号の値を消し、後始末の関数があれば 0 でない値ごとに (欄を作った順に) 呼んだスレッドの上で呼んでから TRUE。最後のエラーは成功なら変えない @test(sake::guests fls::the_default_host_matches_windows)
fn fls_free(ctx: &mut Ctx<'_, '_, Kernel32>, (raw,): (Raw,)) -> Result<Reply, End> {
    let Some(index) = named("FlsFree", raw.get())? else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let Some(values) = ctx.dll_mut().fls.free(index) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    Ok(cleanups(listed(values), FlsDone::Return(TRUE)).absent(Absent::Declined, Reply::Return(TRUE)))
}

/// 呼んだスレッドの番号 `raw` の値を読む。
///
/// # 契約
/// - 拒む: 番号 0 (Windows で測っていない) と最後のエラーを書けなければ `End`
/// - 後: 範囲の外か、呼んだスレッドに欄が無ければ最後のエラーを INVALID_PARAMETER にして 0。そうでなければ最後のエラーを 0 にして値 @test(sake::guests fls::the_default_host_matches_windows) @test(sake::guests x64fls::the_default_host_matches_windows)
fn load(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, raw: u32) -> Result<u64, End> {
    let found = peek(ctx, api, raw)?;
    ctx.set_last_error(if found.is_some() { WinError::SUCCESS } else { WinError::INVALID_PARAMETER })?;
    Ok(found.absent(Absent::Omitted, 0))
}

/// 呼んだスレッドの番号 `raw` の値。番号が範囲の外か、呼んだスレッドに欄が無ければ `None`。最後のエラーは変えない。
fn peek(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, raw: u32) -> Result<Option<u64>, End> {
    let thread = ctx.thread();
    Ok(named(api, raw)?.and_then(|index| ctx.dll().fls.get(thread, index)))
}

/// 呼んだスレッドの番号 `raw` に値を置く。
///
/// # 契約
/// - 拒む: 番号 0 (Windows で測っていない) と最後のエラーを書けなければ `End`
/// - 後: 範囲の外なら INVALID_PARAMETER で FALSE。そうでなければ (番号を使っているかに関わらず) 呼んだスレッドの欄を作って値を置き TRUE。最後のエラーは成功なら変えない @test(sake::guests fls::the_default_host_matches_windows) @test(sake::guests x64fls::the_default_host_matches_windows)
fn put(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, raw: u32, value: u64) -> Result<Reply, End> {
    let Some(index) = named(api, raw)? else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let thread = ctx.thread();
    ctx.dll_mut().fls.set(thread, index, value);
    Ok(Reply::Return(TRUE))
}

/// `FlsPeek(index)`: x64 のプログラムの FlsGetValue2。
pub(crate) fn fls_peek(ctx: &mut Ctx<'_, '_, Kernel32>, (raw,): (Raw,)) -> Result<Reply, End> {
    Ok(Reply::Return64(peek(ctx, "FlsGetValue2", raw.get())?.absent(Absent::NotFound, 0)))
}

/// `FlsLoad(index)`: x64 のプログラムの FlsGetValue。
///
/// # 契約
/// - 拒む: [`load`] の拒むもの
/// - 後: 64 ビットの値 @test(sake::guests x64fls::the_default_host_matches_windows)
pub(crate) fn fls_load(ctx: &mut Ctx<'_, '_, Kernel32>, (raw,): (Raw,)) -> Result<Reply, End> {
    Ok(Reply::Return64(load(ctx, "FlsGetValue", raw.get())?))
}

/// `FlsStore(index, value)`: x64 のプログラムの FlsSetValue。値は 64 ビット。
///
/// # 契約
/// - 拒む: [`put`] の拒むもの
/// - 後: [`put`] の結果 @test(sake::guests x64fls::the_default_host_matches_windows)
pub(crate) fn fls_store(ctx: &mut Ctx<'_, '_, Kernel32>, (raw, WideLow(low), WideHigh(high)): (Raw, WideLow, WideHigh)) -> Result<Reply, End> {
    put(ctx, "FlsSetValue", raw.get(), join(Halves { low, high }))
}

/// ゲストが渡した番号 (確かめる前)。
pub struct Raw(u32);

impl Raw {
    /// ゲストが渡した値。
    #[must_use]
    pub const fn get(&self) -> u32 {
        self.0
    }
}

impl FromArg for Raw {
    fn from_arg(raw: u32) -> Self {
        Raw(raw)
    }
}

sake::portable_low!(Raw);

/// 番号 `raw` の欄 (範囲の外は `None`)。
///
/// # 契約
/// - 拒む: 番号 0 (Windows で測っていない) は `End`
/// - 後: 1 から 4079 の番号 @test(sake::guests fls::the_default_host_matches_windows)
pub fn named(api: &'static str, raw: u32) -> Result<Option<Index>, End> {
    match Index::named(raw) {
        Named::Zero => Err(unsupported(api, Kernel32Case::FlsIndexZero)),
        Named::Slot(index) => Ok(Some(index)),
        Named::Outside => Ok(None),
    }
}
