//! export が別の DLL への回送の DLL と、その名前を引き当てたときに読み込まれる回送先。

use super::paths::{KEPT, keep_user32};
use super::TableModules;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// export が別の DLL への回送の DLL。Windows は、その名前を最初に引き当てたとき (import に書かれていれば起動のとき) に回送先を読み込む。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Forwarding {
    /// 回送の DLL (".dll" を外した小文字)。
    pub(super) name: &'static str,
    /// 引き当てた後に読み込まれている DLL。
    pub(super) brings: &'static str,
    /// それを初めて読み込んだ後の最後のエラー。
    left: WinError,
}

/// 測った回送の DLL。usp10 は guest/loadusp.golden の ScriptItemize (user32 を import する guest/dxfont.golden の scripts.error は変わらない)。
/// xaudio2_8 は guest/loadfwd.golden。
pub(super) const FORWARDING: [Forwarding; 2] = [
    Forwarding { name: "usp10", brings: "user32", left: WinError::SXS_KEY_NOT_FOUND },
    Forwarding { name: "xaudio2_8", brings: "xaudio2_9", left: WinError::SUCCESS },
];

/// `stem` が回送の DLL なら、名前を引き当てた後に読み込まれている DLL。
///
/// # 契約
/// - 拒む: 測った回送の DLL でなければ `None`
/// - 後: [`FORWARDING`] の DLL とその後の最後のエラー @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows)
pub(super) fn found(stem: &str) -> Option<Forwarding> {
    FORWARDING.into_iter().find(|known| known.name == stem)
}

/// 名前を引き当てた回送の DLL `stem` の回送先が [`KEPT`] の DLL なら、放さないものにする。
///
/// # 契約
/// - 後: 回送先が [`KEPT`] の DLL なら [`keep_user32`]、他は何も変えない @test(forwarded_kept_dlls_stay)
/// - 変える: modules
pub(super) fn keep(modules: &mut TableModules, stem: &str) {
    if found(stem).is_some_and(|known| KEPT.iter().any(|&(kept, ..)| kept == known.brings)) {
        keep_user32(modules);
    }
}

/// 読み込んだ表の DLL `stem` の名前を引き当てたことを覚え、回送の DLL の最初なら回送先を読み込んだ後の状態にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 回送の DLL の最初の名前で、回送先が読み込まれていなかったなら、最後のエラーが回送先を読み込んだ後のもの @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引き当てた印を付けた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str) -> Result<(), End>)]
pub(super) fn resolved(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str) -> Result<(), End> {
    let brought = found(stem).filter(|known| !needs::table_present(ctx, known.brings)).map(|known| known.left);
    let first = ctx.dll_mut().table_modules.get_mut(stem).is_some_and(|module| !core::mem::replace(&mut module.resolved, true));
    if first {
        keep(&mut ctx.dll_mut().table_modules, stem);
        if let Some(error) = brought {
            ctx.set_last_error(error)?;
        }
    }
    Ok(())
}
