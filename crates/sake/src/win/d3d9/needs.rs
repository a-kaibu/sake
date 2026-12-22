//! d3d9 が他の DLL とプロセス全体に頼むこと。d3d9 の処理の関数が自分の状態 ([`super::D3d9`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::Resource;

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::ctx::Ctx;
use crate::win::gdi32::{Dib, Lent};
use crate::win::kernel32::vm::Origin;
use crate::win::state;
use crate::win::user32::Hwnd;

use super::D3d9;

/// 資源の中身を置く `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した領域の先頭 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (確保するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32) -> Result<Va, End>)]
pub(super) fn allocate_resource(ctx: &mut Ctx<'_, '_, D3d9>, len: u32) -> Result<Va, End> {
    let reserved = PageLen::covering(len).ok_or(End::Limit(Resource::BackingBytes))?;
    let (win, env) = ctx.whole();
    win.allocate(env, reserved, Origin::Surface)?.map_err(End::Limit)
}

/// [`allocate_resource`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`allocate_resource`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
pub(super) fn release_resource(ctx: &mut Ctx<'_, '_, D3d9>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// 面の画素 `dib` を描く先にするメモリ DC を借りる ([`crate::win::gdi32::Gdi::lend`])。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit`
/// - 後: 面の画素のビットマップを選んだ DC @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`crate::win::gdi32::Gdi::lend`] が途中で止まる
pub(super) fn surface_dc(ctx: &mut Ctx<'_, '_, D3d9>, dib: Dib) -> Result<Lent, End> {
    let (win, _) = ctx.whole();
    win.gdi32.lend(dib).ok_or(End::Limit(Resource::Objects))
}

/// [`surface_dc`] で借りた DC を返す。
///
/// # 契約
/// - 後: DC と面のビットマップが無い @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn drop_surface_dc(ctx: &mut Ctx<'_, '_, D3d9>, lent: &Lent) {
    let (win, _) = ctx.whole();
    win.gdi32.take_back(lent);
}

/// ウィンドウ `hwnd` のクライアント領域の大きさ (user32 のウィンドウの表)。無ければ `None`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 今あるウィンドウのクライアント領域の幅と高さ @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3d9>, u32) -> Option<(u32, u32)>)]
pub(super) fn client_size(ctx: &Ctx<'_, '_, D3d9>, hwnd: u32) -> Option<(u32, u32)> {
    Some(ctx.view().user32.window(hwnd)?.client.size())
}

/// ウィンドウ `hwnd` が見えていれば、クライアント領域の画素を `pixels` にしてホストへ見せる。
///
/// # 契約
/// - 前: `pixels` はクライアント領域の大きさの、青・緑・赤・0 の並び @caller
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 見えていれば面は `pixels`。見えていなければ何も変わらない @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を書き換えた後でホストへ見せる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, Vec<u8>) -> Result<(), End>)]
pub(super) fn show_on_window(ctx: &mut Ctx<'_, '_, D3d9>, hwnd: u32, pixels: Vec<u8>) -> Result<(), End> {
    if !ctx.view().user32.window(hwnd).ok_or(state("装置の窓が無い"))?.visible {
        return Ok(());
    }
    let (win, env) = ctx.whole();
    crate::win::user32::paint::draw_over(&mut win.user32, env, Hwnd(hwnd), |surface| {
        *surface = pixels;
        Ok(())
    })
}

/// 呼び出したスレッドの x87 の計算を単精度 (24 ビットの仮数) にする。丸め方と例外の隠し方は変えない。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: x87 の制御語の精度の欄だけが 0 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(super) fn single_precision(ctx: &mut Ctx<'_, '_, D3d9>) -> Result<(), End> {
    let thread = ctx.thread();
    let (_, core, _) = ctx.parts();
    let fpu = &mut core.threads.get_mut(&thread).ok_or(state("装置を作ったスレッドの状態が無い"))?.cpu.fpu;
    fpu.set_control(super::bits::single_control(fpu.control()));
    Ok(())
}
