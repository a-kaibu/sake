//! 読み込んだ後の数え方: GetModuleHandleExW の数え足しと、FreeLibrary・FreeLibraryAndExitThread の手放し。

use sake_kernel32_core::ledger::releasing::Released;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::args::Hinstance;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake_winload::modules::Counting;
use sake::win::leaf::Requests;
use sake::win::step::ended;
use sake::win::Reply;

/// 終わるスレッドが放すモジュール `handle` の読み込んだ数を一つ減らす (FreeLibraryAndExitThread)。
///
/// # 契約
/// - 拒む: [`release_table`] と [`plug::release`] の拒むもの
/// - 後: 読み込んだモジュールなら数を一つ減らし、実行ファイルと読み込んでいないハンドルは何も変えない。ローダの錠を待つならスレッドを止める答え @test(sake::guests crtthread::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx, requests — 数を減らした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &mut Requests, &str, u32) -> Result<Option<Reply>, End>)]
pub fn release(ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, api: &'static str, handle: u32) -> Result<Option<Reply>, End> {
    if needs::modules(ctx).based(Hinstance(handle)).is_some() {
        return release_guest(ctx, api, handle);
    }
    release_table(ctx, requests, api, handle).map(|_| None)
}

/// 表の DLL `handle` の読み込んだ数を一つ減らす (FreeLibrary と FreeLibraryAndExitThread の共通)。
///
/// # 契約
/// - 拒む: 測っていないクラスだけの DLL の手放しと、他の DLL が一緒に読み込んだだけの DLL の手放しは `api` の `Unsupported`、表の DLL の状態が無ければ `state` の失敗
/// - 後: 読み込んだ表の DLL なら数を一つ減らして真 (名前だけの DLL は、0 になり import にも無ければ最後のエラーを [`super::NamedDll::released`] に、[`RELEASED`] の DLL はその最後のエラーにし、[`UNLOADED`] の DLL が読み込まれていないものになればその最後のエラーにし、名前を引き当てた印も消す)。読み込んでいないハンドルは偽で何も変えない @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests crtthread::the_default_host_matches_windows) @test(sake::guests loaddmo::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows) @test(sake::guests cryptload::the_default_host_matches_windows) @test(sake::guests smallload::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &mut Requests, &str, u32) -> Result<bool, End>)]
pub(super) fn release_table(ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, api: &'static str, handle: u32) -> Result<bool, End> {
    let Some(stem) = needs::table_named(ctx, handle) else {
        return Ok(false);
    };
    let deeds = ctx.core().deeds;
    match ctx.dll_mut().ledger.release(&stem, deeds).map_err(|case| unsupported(api, case))? {
        Released::Missing => Ok(false),
        Released::Held => Ok(true),
        Released::Gone { left } => {
            requests.unloaded(ctx, &stem)?;
            if let Some(error) = left {
                ctx.set_last_error(error)?;
            }
            Ok(true)
        }
    }
}

/// 見つけたモジュール `base` を GetModuleHandleExW が数える。
///
/// # 契約
/// - 拒む: import に無い表の DLL を [`Counting::Pinned`] で留めるのは測っていないので `api` の `Unsupported`、数があふれれば `End`
/// - 後: 表の DLL は [`Counting::Added`] なら読み込んだ数を一つ増やす (guest/modex.golden の count.*)。ゲストの DLL は [`plug::count`]。実行ファイルは放されず、[`Counting::Unchanged`] は数えないので、何も変えない。ローダの錠を待つならスレッドを止める答え @test(sake::guests modex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx, requests — ゲストの DLL の数を数えるために錠に入った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Counting) -> Result<Option<Reply>, End>)]
pub fn count_found(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: u32, counting: Counting) -> Result<Option<Reply>, End> {
    if needs::modules(ctx).based(Hinstance(base)).is_some() {
        return count_guest(ctx, api, base, counting);
    }
    let Some(stem) = needs::table_named(ctx, base) else { return Ok(None) };
    match counting {
        Counting::Unchanged => Ok(None),
        Counting::Added => ctx.dll_mut().ledger.count(&stem, None).map(|()| None).map_err(|case| unsupported(api, case)),
        Counting::Pinned if ctx.dll().ledger.pinned(&stem) => Ok(None),
        Counting::Pinned => Err(unsupported(api, Kernel32Case::PinnedLoadedDll)),
    }
}

/// 見つけたゲストの DLL `base` を GetModuleHandleExW が数える。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Counting) -> Result<Option<Reply>, End>)]
fn count_guest(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: u32, counting: Counting) -> Result<Option<Reply>, End> {
    if counting == Counting::Unchanged {
        return Ok(None);
    }
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(Some(reply));
    }
    needs::modules_mut(ctx).count(Hinstance(base), counting).map_err(|halt| ended(api, halt))?;
    needs::loader_leave(ctx)?;
    Ok(None)
}

/// 終わるスレッドが放すゲストの DLL `base` の数を一つ減らす (FreeLibraryAndExitThread)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<Reply>, End>)]
fn release_guest(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: u32) -> Result<Option<Reply>, End> {
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(Some(reply));
    }
    if !needs::modules_mut(ctx).release(Hinstance(base)).map_err(|halt| ended(api, halt))?.names().is_empty() {
        return Err(unsupported(api, Kernel32Case::GuestDllUnloadedByExit));
    }
    needs::loader_leave(ctx)?;
    Ok(None)
}
