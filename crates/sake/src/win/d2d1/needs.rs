//! d2d1 が他の DLL に頼むこと。d2d1 の処理の関数が自分の状態 ([`super::D2d1`]) の外へ手を伸ばすのは、ここの関数を通すときだけ
//! (規則 ctx-needs)。

use super::D2d1;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::state;
use crate::win::user32::Hwnd;

/// ウィンドウ `hwnd` のクライアント領域の大きさ (user32 のウィンドウの表)。無ければ `None`。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: 今あるウィンドウのクライアント領域の幅と高さ @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D2d1>, u32) -> Option<[u32; 2]>)]
pub(super) fn client_size(ctx: &Ctx<'_, '_, D2d1>, hwnd: u32) -> Option<[u32; 2]> {
    let (width, height) = ctx.view().user32.window(hwnd)?.client.size();
    Some([width, height])
}

/// ウィンドウ `hwnd` があって見えているか。
///
/// # 契約
/// - 後: 今ある、見えているウィンドウなら `true` @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D2d1>, u32) -> bool)]
pub(super) fn window_shown(ctx: &Ctx<'_, '_, D2d1>, hwnd: u32) -> bool {
    ctx.view().user32.window(hwnd).is_some_and(|window| window.visible)
}

/// ウィンドウ `hwnd` のクライアント領域の画素を `pixels` にしてホストへ見せる。
///
/// # 契約
/// - 前: `pixels` はクライアント領域の大きさの、青・緑・赤・0 の並び @caller
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 見えていれば面は `pixels`。見えていなければ何も変わらない @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を書き換えた後でホストへ見せる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, Vec<u8>) -> Result<(), End>)]
pub(super) fn show_on_window(ctx: &mut Ctx<'_, '_, D2d1>, hwnd: u32, pixels: Vec<u8>) -> Result<(), End> {
    if !ctx.view().user32.window(hwnd).ok_or(state("画素を見せるウィンドウが無い"))?.visible {
        return Ok(());
    }
    let (win, env) = ctx.whole();
    crate::win::user32::paint::draw_over(&mut win.user32, env, Hwnd(hwnd), |surface| {
        *surface = pixels;
        Ok(())
    })
}
