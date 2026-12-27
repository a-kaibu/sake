//! export が別の DLL への回送の DLL と、その名前を引き当てたときに読み込まれる回送先。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::dynamic::forwarding::{found, keep};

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
