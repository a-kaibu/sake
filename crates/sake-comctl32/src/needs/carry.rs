//! 続きを持つ処理の頼みを運ぶときに使うもの。

use sake::end::End;
use sake::win::ctx::Ctx;

use crate::Comctl32;

/// comctl32 の手続きの呼ぶ関数のある DLL。
pub(crate) const fn dll_of(library: sake_comctl32_core::outside::Library) -> sake::win::api::Dll {
    use sake::win::api::Dll;
    use sake_comctl32_core::outside::Library;
    match library {
        Library::User32 => Dll::User32,
        Library::Gdi32 => Dll::Gdi32,
        Library::Uxtheme => Dll::Uxtheme,
        Library::Sakeuser32 => Dll::Sakeuser32,
        Library::Comctl32 => Dll::Comctl32,
        Library::Kernel32 => Dll::Kernel32,
    }
}

/// 呼んだ user32 の関数の戻り値。
///
/// # 契約
/// - 拒む: 待ちの解けた知らせは `End`
/// - 後: 戻り値 @test(sake::guests tooltip::the_default_host_matches_windows)
pub(crate) const fn returned(arrived: sake::win::step::Arrived<'_>) -> Result<u32, End> {
    match arrived {
        sake::win::step::Arrived::Long(..) => Err(sake::win::state("x64 の手続きの 32 ビットに収まらない答え")),
        sake::win::step::Arrived::Returned(result, _) => Ok(result),
        sake::win::step::Arrived::Woken(_) => Err(sake::win::state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
    }
}

/// user32 の関数 `name` を `args` で呼び、戻ったら `keep` の続き。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests rebar::the_default_host_matches_windows)
pub(crate) fn call_user32<T, N: sake_save::Save + Clone + core::fmt::Debug + 'static>(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, keep: sake::win::step::Keep<N>) -> Result<sake::win::step::Carried<T, N>, End> {
    call(ctx, (sake::win::api::Dll::User32, name), args, keep)
}

/// `dll` の関数 `name` を `args` で呼び、戻ったら `keep` の続き。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests toolbarshow::the_default_host_matches_windows)
pub(crate) fn call<T, N: sake_save::Save + Clone + core::fmt::Debug + 'static>(ctx: &mut Ctx<'_, '_, Comctl32>, (dll, name): (sake::win::api::Dll, &str), args: Vec<u32>, keep: sake::win::step::Keep<N>) -> Result<sake::win::step::Carried<T, N>, End> {
    let target = ctx.whole().0.api_gate(dll, name)?;
    Ok(call_guest(target, args, keep))
}

/// ゲストの関数 `target` を `args` で呼び、戻ったら `keep` の続き。
///
/// # 契約
/// - 後: 呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
pub(crate) fn call_guest<T, N: sake_save::Save + Clone + core::fmt::Debug + 'static>(target: u32, args: Vec<u32>, keep: sake::win::step::Keep<N>) -> sake::win::step::Carried<T, N> {
    let args = args.into_iter().map(sake::win::callback::Arg::Value).collect();
    sake::win::step::Carried::Later(sake::win::Reply::Call(sake::win::callback::Callback { target, args, then: keep.then() }))
}

/// 呼んだゲストの関数の戻り値と、読み戻した中身。
///
/// # 契約
/// - 拒む: 待ちの解けた知らせは `End`
/// - 後: 戻り @test(sake::guests imagelist::the_default_host_matches_windows)
pub(crate) fn invoked(arrived: sake::win::step::Arrived<'_>) -> Result<sake_winapi::invoke::Returned, End> {
    <sake_winapi::invoke::Invoke as sake::win::step::Carry<Comctl32>>::received(arrived)
}
