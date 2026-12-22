//! ddraw が他の DLL とプロセス全体に頼むこと。ddraw の処理の関数が自分の状態 ([`super::Ddraw`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::Resource;

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::ctx::Ctx;
use crate::win::gdi32::{Bitmap as GdiBitmap, Dib, Hgdi, Object as GdiObject, Surface as GdiSurface};
use crate::win::kernel32::vm::Origin;
use crate::win::state;
use crate::win::user32::{Hwnd, Window};

use super::Ddraw;

/// 面の画素か頂点バッファを置く `reserved` の領域をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した領域の先頭 @test(sake::ddraw ddraw::the_ddraw_scenario_matches_windows)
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
/// - 後: 領域が無い @test(sake::ddraw ddraw::the_ddraw_scenario_matches_windows)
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
#[flux_rs::spec(fn(&Ctx<Ddraw>) -> (i32, i32))]
pub(super) const fn screen_size(ctx: &Ctx<'_, '_, Ddraw>) -> (i32, i32) {
    ctx.view().user32.desktop.screen.size()
}

/// ウィンドウ `hwnd` (user32 のウィンドウの表)。無いか壊したなら `None`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 今あるウィンドウならその状態 @test(sake::guests ddclip::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn window_of<'a>(ctx: &'a Ctx<'_, '_, Ddraw>, hwnd: Hwnd) -> Option<&'a Window> {
    ctx.view().user32.window(hwnd.0)
}

/// ウィンドウ `hwnd` の面を `draw` で書き換え、描いた印を付けてホストへ見せる (user32 の描画)。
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
    win.user32.draw(hwnd, draw).ok_or(state("クリッパのウィンドウが無い"))??;
    crate::win::user32::paint::present(&mut win.user32, env, hwnd);
    Ok(())
}

/// 面の画素 `dib` を描く先にするメモリ DC を作る (gdi32 のオブジェクトの表)。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit`
/// - 後: DIB のビットマップを選んだ DC のハンドル @test(sake::guests dddc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを入れた後で DC を入れられなければ、ビットマップを外してから止まる
/// - 順序: ビットマップを入れてから DC を入れる
pub(super) fn surface_dc(ctx: &mut Ctx<'_, '_, Ddraw>, dib: Dib) -> Result<Hgdi, End> {
    let (win, _) = ctx.whole();
    let bitmap = win.gdi32.insert(GdiObject::Bitmap(GdiBitmap::Dib(dib), None)).ok_or(End::Limit(Resource::Objects))?;
    let dc = win.gdi32.new_dc(GdiSurface::Bitmap(bitmap), None);
    let Some(dc) = win.gdi32.insert(GdiObject::Dc(dc)) else {
        win.gdi32.remove(bitmap);
        return Err(End::Limit(Resource::Objects));
    };
    Ok(dc)
}

/// 画面の DC (gdi32 のオブジェクトの表)。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit`
/// - 後: 新しい画面の DC のハンドル @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトの表に置けずに止まる
pub(super) fn screen_dc(ctx: &mut Ctx<'_, '_, Ddraw>) -> Result<Hgdi, End> {
    ctx.whole().0.gdi32.screen_dc().ok_or(End::Limit(Resource::Objects))
}

/// [`screen_dc`] で作った DC `hdc` を消す。
///
/// # 契約
/// - 後: DC が無い @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn drop_screen_dc(ctx: &mut Ctx<'_, '_, Ddraw>, hdc: Hgdi) {
    ctx.whole().0.gdi32.retire_dc(hdc);
}

/// DC `hdc` に選んだビットマップ。DC でないかビットマップを選んでいなければ `None`。
///
/// # 契約
/// - 拒む: なし
/// - 後: DC の選んだビットマップのハンドル @test(sake::guests dddc::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn dc_bitmap(ctx: &Ctx<'_, '_, Ddraw>, hdc: Hgdi) -> Option<Hgdi> {
    ctx.view().gdi32.dc_ref(hdc).and_then(super::super::gdi32::DcState::bitmap)
}

/// [`surface_dc`] で作った DC `hdc` とそのビットマップ `bitmap` を消す。
///
/// # 契約
/// - 前: `bitmap` は [`dc_bitmap`] が `hdc` について返したもの @caller
/// - 後: DC とビットマップが無い @test(sake::guests dddc::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn drop_surface_dc(ctx: &mut Ctx<'_, '_, Ddraw>, hdc: Hgdi, bitmap: Hgdi) {
    let (win, _) = ctx.whole();
    win.gdi32.retire_dc(hdc);
    win.gdi32.remove(bitmap);
}
