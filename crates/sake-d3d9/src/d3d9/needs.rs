//! d3d9 が他の DLL とプロセス全体に頼むこと。d3d9 の処理の関数が自分の状態 ([`super::D3d9`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use kome::Resource;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::float::thread;
use sake_gdi32::{Dib, Lent};

use super::D3d9;

/// 面の画素 `dib` を描く先にするメモリ DC を借りる ([`sake_gdi32::Gdi::lend`])。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit`
/// - 後: 面の画素のビットマップを選んだ DC @test(sake::guests d3d9tex::the_default_host_matches_windows)
pub(super) fn surface_dc(ctx: &mut Ctx<'_, '_, D3d9>, dib: Dib) -> Result<Lent, End> {
    let desk = ctx.under_mut();
    desk.gdi.lend(dib).ok_or(End::Limit(Resource::Objects))
}

/// [`surface_dc`] で借りた DC を返す。
///
/// # 契約
/// - 後: DC と面のビットマップが無い @test(sake::guests d3d9tex::the_default_host_matches_windows)
pub(super) fn drop_surface_dc(ctx: &mut Ctx<'_, '_, D3d9>, lent: &Lent) {
    let desk = ctx.under_mut();
    desk.gdi.take_back(lent);
}

/// ウィンドウ `hwnd` のクライアント領域の大きさ (user32 のウィンドウの表)。無ければ `None`。
///
/// # 契約
/// - 後: 今あるウィンドウのクライアント領域の幅と高さ @test(sake::guests d3d9init::the_default_host_matches_windows)
pub(super) fn client_size(ctx: &Ctx<'_, '_, D3d9>, hwnd: u32) -> Option<(u32, u32)> {
    Some(ctx.under().user.window(hwnd)?.client().size())
}

/// 呼び出したスレッドの x87 の計算を単精度 (24 ビットの仮数) にする。丸め方と例外の隠し方は変えない。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: x87 の制御語の精度の欄だけが 0 @test(sake::guests d3d9init::the_default_host_matches_windows)
pub(super) fn single_precision(ctx: &mut Ctx<'_, '_, D3d9>) -> Result<(), End> {
    let fpu = &mut thread::cpu(ctx)?.fpu;
    fpu.set_control(sake_d3d9_core::d3d9::bits::single_control(fpu.control()));
    Ok(())
}
