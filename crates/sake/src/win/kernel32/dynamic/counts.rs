//! 読み込んだ後の数え方: GetModuleHandleExW の数え足しと、FreeLibrary・FreeLibraryAndExitThread の手放し。

use super::{class_dll_release_unmeasured, count_load, load_state, named_dll, plug};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::library::Counting;
use crate::win::kernel32::needs;
use crate::win::leaf::Requests;
use crate::win::{Reply, state};

/// 関数を作る DLL のうち、(回送の DLL と一緒でも) 読み込まれていないものになると最後のエラーが変わる DLL と、その値 (guest/loadfwd.golden の free の行)。
const UNLOADED: [(&str, WinError); 1] = [("xaudio2_9", WinError::SUCCESS)];

/// 関数を作る DLL のうち、自分の読み込みを全て放したときに最後のエラーが変わる DLL と、その値 (crypt32 は guest/cryptload.golden の
/// free.last、imagehlp と msdmo は guest/smallload.golden)。他の DLL と一緒に放されるときは変えない (guest/dynamic.golden の ddraw の行)。
const RELEASED: [(&str, WinError); 3] =
    [("crypt32", WinError::INVALID_HANDLE), ("imagehlp", WinError::SUCCESS), ("msdmo", WinError::SUCCESS)];

/// 終わるスレッドが放すモジュール `handle` の読み込んだ数を一つ減らす (FreeLibraryAndExitThread)。
///
/// # 契約
/// - 拒む: [`release_table`] と [`plug::release`] の拒むもの
/// - 後: 読み込んだモジュールなら数を一つ減らし、実行ファイルと読み込んでいないハンドルは何も変えない。ローダの錠を待つならスレッドを止める答え @test(sake::guests crtthread::the_default_host_matches_windows)
/// - 変える: ctx, requests
/// - 失敗: 変えうる ctx, requests — 数を減らした後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &mut Requests, &str, u32) -> Result<Option<Reply>, End>)]
pub(in crate::win::kernel32) fn release(ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, api: &'static str, handle: u32) -> Result<Option<Reply>, End> {
    if ctx.core().modules.iter().any(|loaded| loaded.base == handle) {
        return plug::release(ctx, api, handle);
    }
    release_table(ctx, requests, api, handle).map(|_| None)
}

/// 表の DLL `handle` の読み込んだ数を一つ減らす (FreeLibrary と FreeLibraryAndExitThread の共通)。
///
/// # 契約
/// - 拒む: 測っていないクラスだけの DLL の手放しと、他の DLL が一緒に読み込んだだけの DLL の手放しは `api` の `Unsupported`、表の DLL の状態が無ければ `state` の失敗
/// - 後: 読み込んだ表の DLL なら数を一つ減らして真 (名前だけの DLL は、0 になり import にも無ければ最後のエラーを [`super::NamedDll::released`] に、[`RELEASED`] の DLL はその最後のエラーにし、[`UNLOADED`] の DLL が読み込まれていないものになればその最後のエラーにし、名前を引き当てた印も消す)。読み込んでいないハンドルは偽で何も変えない @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests crtthread::the_default_host_matches_windows) @test(sake::guests loaddmo::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows) @test(sake::guests cryptload::the_default_host_matches_windows) @test(sake::guests smallload::the_default_host_matches_windows)
/// - 変える: ctx, requests
/// - 失敗: 変えうる ctx, requests — 数を減らした後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &mut Requests, &str, u32) -> Result<bool, End>)]
pub(super) fn release_table(ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, api: &'static str, handle: u32) -> Result<bool, End> {
    let Some(stem) = needs::table_named(ctx, handle) else {
        return Ok(false);
    };
    if class_dll_release_unmeasured(&ctx.dll().table_modules, &stem) {
        return Err(unsupported(api, Kernel32Case::ClassDllRelease));
    }
    if needs::companion(ctx, &stem) && load_state(&ctx.dll().table_modules, &stem).0 {
        return Err(unsupported(api, Kernel32Case::CompanionRelease));
    }
    let mut watched = Vec::new();
    for (dll, error) in UNLOADED {
        if needs::table_present(ctx, dll) {
            watched.push((dll, error));
        }
    }
    let module = ctx.dll_mut().table_modules.get_mut(&stem).ok_or(state("表の DLL の状態が無い"))?;
    let Some(loads) = after_release(module.loads, module.imported) else {
        return Ok(false);
    };
    module.loads = loads;
    let gone = loads == 0 && !module.imported;
    if gone {
        module.resolved = false;
        requests.unloaded(ctx, &stem)?;
    }
    let own = RELEASED.iter().find(|(dll, _)| *dll == stem).map(|(_, error)| *error);
    if gone && let Some(error) = named_dll(&stem).and_then(|dll| dll.released).or(own) {
        ctx.set_last_error(error)?;
    }
    for (dll, error) in watched {
        if !needs::table_present(ctx, dll) {
            ctx.set_last_error(error)?;
        }
    }
    Ok(true)
}

/// 読み込んだ数 `loads` の表の DLL を一つ放した後の数。
///
/// # 契約
/// - 拒む: 読み込んでいない (数が 0 で import にも無い) なら `None`
/// - 後: 数を一つ減らす。import に書かれた DLL の数は 0 より下がらない @kani(release_counts_down) @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests crtthread::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (一つ減らすだけ)
pub(super) const fn after_release(loads: u32, imported: bool) -> Option<u32> {
    if loads == 0 && !imported { None } else { Some(loads.saturating_sub(1)) }
}

/// 見つけたモジュール `base` を GetModuleHandleExW が数える。
///
/// # 契約
/// - 拒む: import に無い表の DLL を [`Counting::Pinned`] で留めるのは測っていないので `api` の `Unsupported`、数があふれれば `End`
/// - 後: 表の DLL は [`Counting::Added`] なら読み込んだ数を一つ増やす (guest/modex.golden の count.*)。ゲストの DLL は [`plug::count`]。実行ファイルは放されず、[`Counting::Unchanged`] は数えないので、何も変えない。ローダの錠を待つならスレッドを止める答え @test(sake::guests modex::the_default_host_matches_windows)
/// - 変える: ctx, requests
/// - 失敗: 変えうる ctx, requests — ゲストの DLL の数を数えるために錠に入った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Counting) -> Result<Option<Reply>, End>)]
pub(in crate::win::kernel32) fn count_found(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: u32, counting: Counting) -> Result<Option<Reply>, End> {
    if ctx.core().modules.iter().any(|loaded| loaded.base == base) {
        return plug::count(ctx, api, base, counting);
    }
    let Some(stem) = needs::table_named(ctx, base) else { return Ok(None) };
    match counting {
        Counting::Unchanged => Ok(None),
        Counting::Added => count_load(ctx.dll_mut(), api, &stem, None).map(|_| None),
        Counting::Pinned if ctx.dll().table_modules.get(&stem).is_some_and(|module| module.imported) => Ok(None),
        Counting::Pinned => Err(unsupported(api, Kernel32Case::PinnedLoadedDll)),
    }
}
