//! d3d8 が他の DLL とプロセス全体に頼むこと。d3d8 の処理の関数が自分の状態 ([`super::D3d8`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::state;
use crate::win::user32::Hwnd;
use crate::win::user32::cursor::{Cursor, Hcursor};
use crate::win::user32::Point;

use super::D3d8;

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
/// - 失敗: 変えうる ctx — 窓へ画素を写す途中で止まる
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

/// カーソル `cursor` を user32 に置く。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `api` の `End`
/// - 後: 新しいカーソルのハンドル @test(sake::guests d3d8cursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, Cursor) -> Result<Hcursor, End>)]
pub(super) fn insert_cursor(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, cursor: Cursor) -> Result<Hcursor, End> {
    let (win, _) = ctx.whole();
    win.user32.cursors.insert(cursor).ok_or(unsupported(api, User32Case::CursorHandlesExhausted))
}

/// カーソル `cursor` を DestroyCursor と同じに消す。
///
/// # 契約
/// - 後: 今のカーソルなら、選ばれなくなったときに消える @test(sake::guests d3d8cursor::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<D3d8>, Hcursor))]
pub(super) fn destroy_cursor(ctx: &mut Ctx<'_, '_, D3d8>, cursor: Hcursor) {
    let (win, _) = ctx.whole();
    win.user32.cursors.destroy(cursor);
}

/// 呼び出したスレッドの今のカーソル。
///
/// # 契約
/// - 後: GetCursor の答え (NULL なら `None`) @test(sake::guests d3d8cursor::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<D3d8>) -> Option<Hcursor>)]
pub(super) fn current_cursor(ctx: &Ctx<'_, '_, D3d8>) -> Option<Hcursor> {
    ctx.view().user32.cursors.of(ctx.thread())
}

/// 呼び出したスレッドの今のカーソルを `cursor` (`None` なら NULL) にする。
///
/// # 契約
/// - 後: SetCursor と同じ @test(sake::guests d3d8cursor::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<D3d8>, Option<Hcursor>))]
pub(super) fn select_cursor(ctx: &mut Ctx<'_, '_, D3d8>, cursor: Option<Hcursor>) {
    let thread = ctx.thread();
    let (win, _) = ctx.whole();
    win.user32.cursors.select(thread, cursor);
}

/// ポインタを画面の `at` へ動かす。
///
/// # 契約
/// - 拒む: SetCursorPos の拒む動きなら `api` の `End`
/// - 後: SetCursorPos と同じ @test(sake::guests d3d8cursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — カーソルを動かす途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (画面の内へ収める)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, (i32, i32)) -> Result<(), End>)]
pub(super) fn point_at(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, (x, y): (i32, i32)) -> Result<(), End> {
    let (win, env) = ctx.whole();
    crate::win::user32::input::place_cursor(&mut win.user32, env, api, Point { x, y })
}

/// 大きさ `size` の画面の画素 (青・緑・赤・0 の並び、上の行から)。
///
/// # 契約
/// - 後: 見えるウィンドウのクライアントを Z 順の奥から重ねた画素。他は黒 @test(sake::guests d3d8cursor::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (画素を並べるだけ)
#[flux_rs::spec(fn(&Ctx<D3d8>, (u32, u32)) -> Vec<u8>)]
pub(super) fn screen(ctx: &Ctx<'_, '_, D3d8>, size: (u32, u32)) -> Vec<u8> {
    ctx.view().user32.screen_pixels(size)
}
