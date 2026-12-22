//! d3d8 が他の DLL とプロセス全体に頼むこと。d3d8 の処理の関数が自分の状態 ([`super::D3d8`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::Resource;

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::ctx::Ctx;
use crate::win::kernel32::vm::Origin;
use crate::win::state;
use crate::win::user32::Hwnd;

use super::D3d8;

/// 資源の中身を置く `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した領域の先頭 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (確保するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, u32) -> Result<Va, End>)]
pub(super) fn guest_bytes(ctx: &mut Ctx<'_, '_, D3d8>, len: u32) -> Result<Va, End> {
    let pages = PageLen::covering(len).ok_or(End::Limit(Resource::BackingBytes))?;
    let (win, env) = ctx.whole();
    win.allocate(env, pages, Origin::Surface)?.map_err(End::Limit)
}

/// [`guest_bytes`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`guest_bytes`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, Va) -> Result<(), End>)]
pub(super) fn free_guest_bytes(ctx: &mut Ctx<'_, '_, D3d8>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// ウィンドウ `hwnd` のクライアント領域の大きさ (user32 のウィンドウの表)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: クライアント領域の幅と高さ @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3d8>, u32) -> Option<(u32, u32)>)]
pub(super) fn client_area(ctx: &Ctx<'_, '_, D3d8>, hwnd: u32) -> Option<(u32, u32)> {
    ctx.view().user32.window(hwnd).map(|window| window.client.size())
}

/// ウィンドウ `hwnd` が見えているか。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: 見えていれば真 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3d8>, u32) -> Option<bool>)]
pub(super) fn shown(ctx: &Ctx<'_, '_, D3d8>, hwnd: u32) -> Option<bool> {
    ctx.view().user32.window(hwnd).map(|window| window.visible)
}

/// ウィンドウ `hwnd` のクライアント領域の画素を `pixels` にして、ホストへ見せる (user32 の描画)。
///
/// # 契約
/// - 前: `pixels` はクライアント領域の大きさの、青・緑・赤・0 の並び @caller
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 面は `pixels` で、ホストへの出力に足した sake::guests ddclip::the_default_host_matches_windows
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, u32, Vec<u8>) -> Result<(), End>)]
pub(super) fn show(ctx: &mut Ctx<'_, '_, D3d8>, hwnd: u32, pixels: Vec<u8>) -> Result<(), End> {
    let (win, env) = ctx.whole();
    let replace = |surface: &mut Vec<u8>| {
        *surface = pixels;
        Ok::<(), End>(())
    };
    win.user32.draw(Hwnd(hwnd), replace).ok_or(state("表へ出すウィンドウが無い"))??;
    crate::win::user32::paint::present(&mut win.user32, env, Hwnd(hwnd));
    Ok(())
}

/// 呼び出したスレッドの x87 の計算を単精度 (24 ビットの仮数) にする。丸め方と例外の隠し方は変えない。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: x87 の制御語の精度の欄 (8 と 9 の桁) だけが 0 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<D3d8>) -> Result<(), End>)]
pub(super) fn use_single_precision(ctx: &mut Ctx<'_, '_, D3d8>) -> Result<(), End> {
    let thread = ctx.thread();
    let (_, core, _) = ctx.parts();
    let cpu = &mut core.threads.get_mut(&thread).ok_or(state("装置を作るスレッドの状態が無い"))?.cpu;
    let control = cpu.fpu.control();
    cpu.fpu.set_control(control & !0x0300);
    Ok(())
}
