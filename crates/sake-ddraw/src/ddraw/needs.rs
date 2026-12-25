//! ddraw が他の DLL とプロセス全体に頼むこと。ddraw の処理の関数が自分の状態 ([`super::Ddraw`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use kome::Resource;

use sake::end::End;
use sake::guest::{PageLen, Va};
use sake::win::ctx::Ctx;
use sake::win::gdi32::{Dib, Hgdi, Lent};
use sake::win::kernel32::vm::Origin;
use sake::win::args::Hwnd;
use sake::win::user32::Window;

use super::Ddraw;

/// 面の画素か頂点バッファを置く `reserved` の領域をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した領域の先頭 @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, PageLen) -> Result<Va, End>)]
pub(super) fn allocate_pixels(ctx: &mut Ctx<'_, '_, Ddraw>, reserved: PageLen) -> Result<Va, End> {
    let (win, env) = ctx.whole();
    win.allocate(env, reserved, Origin::Surface)?.map_err(End::Limit)
}

/// [`allocate_pixels`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`allocate_pixels`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
pub(super) fn release_pixels(ctx: &mut Ctx<'_, '_, Ddraw>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// 画面の大きさ (user32 のデスクトップ)。
///
/// # 契約
/// - 後: 実行の設定の画面の幅と高さ @test(sake::guests screenhd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態の値を返すだけ
pub(super) const fn screen_size(ctx: &Ctx<'_, '_, Ddraw>) -> (i32, i32) {
    ctx.view().shared.user32.desktop.screen.size()
}

/// ウィンドウ `hwnd` (user32 のウィンドウの表)。無いか壊したなら `None`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 今あるウィンドウならその状態 @test(sake::guests ddclip::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn window_of<'a>(ctx: &'a Ctx<'_, '_, Ddraw>, hwnd: Hwnd) -> Option<&'a Window> {
    ctx.view().shared.user32.window(hwnd.0)
}

/// ウィンドウ `hwnd` の面を `draw` で書き換えてホストへ見せる ([`sake::win::user32::paint::draw_over`])。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、`draw` が拒めば `End`
/// - 後: `draw` が書いたウィンドウの面をホストへの出力に足した @test(sake::guests ddclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `draw` が書く途中で止まる
/// - 順序: 書いてから描いた印を付け、最後にホストへ見せる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Ddraw>, Hwnd, F) -> Result<(), End>)]
pub(super) fn draw_on_window<F: FnOnce(&mut Vec<u8>) -> Result<(), End>>(ctx: &mut Ctx<'_, '_, Ddraw>, hwnd: Hwnd, draw: F) -> Result<(), End> {
    let (win, env) = ctx.whole();
    sake::win::user32::paint::draw_over(&mut win.shared.user32, env, hwnd, draw)
}

/// 面の画素 `dib` を描く先にするメモリ DC を借りる ([`sake::win::gdi32::Gdi::lend`])。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit`
/// - 後: DIB のビットマップを選んだ DC @test(sake::guests dddc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`sake::win::gdi32::Gdi::lend`] が途中で止まる
pub(super) fn surface_dc(ctx: &mut Ctx<'_, '_, Ddraw>, dib: Dib) -> Result<Lent, End> {
    let (win, _) = ctx.whole();
    win.shared.gdi32.lend(dib).ok_or(End::Limit(Resource::Objects))
}

/// 画面の DC (gdi32 のオブジェクトの表)。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit`
/// - 後: 新しい画面の DC のハンドル @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトの表に置けずに止まる
pub(super) fn screen_dc(ctx: &mut Ctx<'_, '_, Ddraw>) -> Result<Hgdi, End> {
    ctx.whole().0.shared.gdi32.screen_dc().ok_or(End::Limit(Resource::Objects))
}

/// [`screen_dc`] で作った DC `hdc` を消す。
///
/// # 契約
/// - 後: DC が無い @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn drop_screen_dc(ctx: &mut Ctx<'_, '_, Ddraw>, hdc: Hgdi) {
    ctx.whole().0.shared.gdi32.retire_dc(hdc);
}

/// [`surface_dc`] で借りた DC を返す。
///
/// # 契約
/// - 後: DC と面のビットマップが無い @test(sake::guests dddc::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn drop_surface_dc(ctx: &mut Ctx<'_, '_, Ddraw>, lent: &Lent) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.take_back(lent);
}
