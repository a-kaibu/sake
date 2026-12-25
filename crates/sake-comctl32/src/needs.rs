//! comctl32 が他の DLL に頼むこと。comctl32 の処理の関数が自分の状態 ([`super::Comctl32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_gdi32::Gdi;
use sake_user32::User;
use sake_user32::cursor::Hcursor;
use sake_user32::iconinfo::Planes;
use sake::win::api::unsupported;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{Bool32, ScrollBar};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::draw::{self, Grain, Place, Share, Side, Stamp};
use sake_gdi32::surface::Rgb;
use sake_gdi32::packed::Pixels;
use sake::win::kernel32::heap;
use sake_user32::frame::FirstUse;
use sake::win::args::Hwnd;

use super::Comctl32;

/// user32 のアイコンかカーソル `icon` の面の写し。
///
/// # 契約
/// - 拒む: [`sake_user32::iconinfo::copied`] の拒むハンドルは `api` の `Unsupported`
/// - 後: 面。無いハンドルなら `None` @test(sake::guests iconlist::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn icon_planes(ctx: &Ctx<'_, '_, Comctl32>, api: &'static str, icon: Hcursor) -> Result<Option<Planes>, End> {
    sake_user32::iconinfo::copied(&ctx.under().user, icon).map_err(|case| unsupported(api, case))
}

/// user32 に、プロセスで一度だけの準備の前置きとして測っていないウィンドウの手続きを呼んだと伝える。
///
/// # 契約
/// - 後: まだの準備は分からなくなる ([`FirstUse::UNMEASURED`]) @test(sake::guests flatform::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) const fn procedure_called(ctx: &mut Ctx<'_, '_, Comctl32>) {
    ctx.under_mut().user.local.metrics.saw(FirstUse::UNMEASURED);
}

/// user32 にウィンドウの標準のスクロールバーの範囲を置かせる (SetScrollInfo の処理。`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`sake_user32::scroll::place_range`] の拒むもの
/// - 後: 範囲を置いて最後のエラーを決める列を始める答え @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (user32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_scroll_info(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (hwnd, bar, info, redraw): (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
    sake_user32::scroll::place_range(&mut ctx.on::<User>(), api, (hwnd, bar, info, redraw))
}

/// user32 にウィンドウの標準のスクロールバーの位置を尋ねる (GetScrollPos の処理。`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`sake_user32::scroll::position`] の拒むもの
/// - 後: 位置と最後のエラーを決めた答え @test(sake::guests qlieform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (user32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (Hwnd, ScrollBar)) -> Result<Reply, End>)]
pub(super) fn scroll_pos(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, args: (Hwnd, ScrollBar)) -> Result<Reply, End> {
    sake_user32::scroll::position(&mut ctx.on::<User>(), api, args)
}

/// 詰めた DIB から読んだ画素 `pixels` の 32 ビットの装置のビットマップを gdi32 に作る。
///
/// # 契約
/// - 拒む: [`sake_gdi32::device::insert_packed`] の拒むもの
/// - 後: 新しいビットマップのハンドル @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさは `packed::header_of` が作ったもの (16M 画素以下)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32, u32, Pixels) -> Result<Hgdi, End>)]
pub(super) fn color_bitmap(ctx: &mut Ctx<'_, '_, Comctl32>, width: u32, height: u32, pixels: Pixels) -> Result<Hgdi, End> {
    sake_gdi32::device::insert_packed(&mut ctx.on::<Gdi>(), width, height, pixels).map(Hgdi)
}

/// 詰めた DIB から読んだ画素 `pixels` の白黒の装置のビットマップを gdi32 に作る。
///
/// # 契約
/// - 拒む: [`sake_gdi32::device::insert_mono`] の拒むもの
/// - 後: 新しいビットマップのハンドル @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさは `packed::header_of` が作ったもの (16M 画素以下)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32, u32, Pixels) -> Result<Hgdi, End>)]
pub(super) fn mask_bitmap(ctx: &mut Ctx<'_, '_, Comctl32>, width: u32, height: u32, pixels: Pixels) -> Result<Hgdi, End> {
    sake_gdi32::device::insert_mono(&mut ctx.on::<Gdi>(), width, height, pixels.colors).map(Hgdi)
}

/// 32 ビットの DIB のビットマップを gdi32 に作る。
///
/// # 契約
/// - 拒む: [`sake_gdi32::api::strip_dib`] の拒むもの
/// - 後: 新しいビットマップのハンドルと、画素のメモリの先頭 @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, u32, u32) -> Result<(Hgdi, Va), End>)]
pub(super) fn section_bitmap(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, width: u32, height: u32) -> Result<(Hgdi, Va), End> {
    sake_gdi32::api::strip_dib(&mut ctx.on::<Gdi>(), api, width, height)
}

/// gdi32 のビットマップを消す。
///
/// # 契約
/// - 拒む: [`sake_gdi32::api::delete_object`] の拒むもの (DC に選んであるビットマップなど)
/// - 後: ビットマップが無い @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素のメモリを返す途中で止まる
pub(super) fn delete_bitmap(ctx: &mut Ctx<'_, '_, Comctl32>, bitmap: Hgdi) -> Result<(), End> {
    sake_gdi32::api::delete_object(&mut ctx.on::<Gdi>(), (Hgdi(bitmap.0),)).map(|_| ())
}

/// マウスの離れを追跡する (user32 の [`sake_user32::input::track::track_mouse_event`])。
///
/// # 契約
/// - 拒む: user32 の TrackMouseEvent の拒むもの
/// - 後: user32 の TrackMouseEvent の答え @test(sake::guests trackcc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 追跡を替えた後で WM_MOUSELEAVE を積む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32) -> Result<Reply, End>)]
pub(super) fn track_mouse(ctx: &mut Ctx<'_, '_, Comctl32>, event: u32) -> Result<Reply, End> {
    sake_user32::input::track::track_mouse_event(&mut ctx.on::<User>(), (Va::new(event),))
}

/// プロセスのヒープから `size` バイトのブロックを取る。
///
/// # 契約
/// - 拒む: 確保できなければ `None`。領域を足す途中の失敗は `End`
/// - 後: 使っているブロックの先頭 @test(sake::guests proppage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Comctl32>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// プロセスのヒープの使っているブロック `start` を返す。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを解放して `true` @test(sake::guests proppage::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Comctl32>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}

/// user32 のウィンドウ `hwnd` の手続きを、平らなスクロールバーの手続き (FlatProc) に差し替える。
///
/// # 契約
/// - 拒む: 境界の入口が尽きれば内部の不変条件の違反
/// - 後: 元の手続きのアドレス。無いウィンドウは `None` で何も変えない @test(sake::guests flatform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Hwnd) -> Result<Option<u32>, End>)]
pub(super) fn subclass(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: Hwnd) -> Result<Option<u32>, End> {
    let gate = ctx.entry_address(sake::win::api::Dll::Comctl32, "FlatProc")?;
    let desk = ctx.under_mut();
    Ok(desk.user.windows.get_mut(hwnd).map(|window| core::mem::replace(&mut window.proc_addr, gate)))
}

/// user32 の無いウィンドウ `hwnd` の最後のエラー ([`sake_user32::imewnd::absent`])。
///
/// # 契約
/// - 拒む: [`sake_user32::imewnd::absent`] の拒むハンドルなら `End`
/// - 後: ウィンドウがあれば `None`、無ければその最後のエラー @test(sake::guests flatform::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn absent(ctx: &Ctx<'_, '_, Comctl32>, hwnd: Hwnd) -> Result<Option<WinError>, End> {
    let user = &ctx.under().user;
    if user.window(hwnd.0).is_some() { Ok(None) } else { sake_user32::imewnd::absent(user, hwnd.0).map(Some) }
}

/// [`draw::make_strip`] を頼む。
///
/// # 契約
/// - 拒む: ビットマップを作れなければ `End`
/// - 後: 画素が全て 0 の帯のビットマップ @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさと座標はどの値でも (gdi32 が断るか切る)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Grain, (u32, u32)) -> Result<Hgdi, End>)]
pub(super) fn make_strip(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, grain: Grain, size: (u32, u32)) -> Result<Hgdi, End> {
    draw::make_strip(&mut ctx.on::<Gdi>(), api, grain, size)
}

/// [`draw::stamp_strip`] を頼む。
///
/// # 契約
/// - 拒む: 写せないビットマップと DC は `End`
/// - 後: ビットマップの一部を写した @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさと座標はどの値でも (gdi32 が断るか切る)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Side, Side, Place, Stamp) -> Result<(), End>)]
pub(super) fn stamp_strip(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, onto: Side, source: Side, place: Place, stamp: Stamp) -> Result<(), End> {
    draw::stamp_strip(&mut ctx.on::<Gdi>(), api, onto, source, place, stamp)
}

/// [`draw::tint_strip`] を頼む。
///
/// # 契約
/// - 拒む: 読み書きできないビットマップは `End`
/// - 後: マスクの白い画素が `color` @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさと座標はどの値でも (gdi32 が断るか切る)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Hgdi, Hgdi, Place, Rgb) -> Result<(), End>)]
pub(super) fn tint_strip(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bitmap: Hgdi, mask: Hgdi, place: Place, color: Rgb) -> Result<(), End> {
    draw::tint_strip(&mut ctx.on::<Gdi>(), api, bitmap, mask, place, color)
}

/// [`draw::mix_strip`] を頼む。
///
/// # 契約
/// - 拒む: 読み書きできないビットマップは `End`
/// - 後: 写した画素が `other` (`None` なら写す先の画素) と混ぜた色 @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさと座標はどの値でも (gdi32 が断るか切る)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Hgdi, Place, Option<Rgb>, Share) -> Result<(), End>)]
pub(super) fn mix_strip(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bitmap: Hgdi, place: Place, other: Option<Rgb>, share: Share) -> Result<(), End> {
    draw::mix_strip(&mut ctx.on::<Gdi>(), api, bitmap, place, other, share)
}

/// [`draw::strip_pixels`] を頼む。
///
/// # 契約
/// - 拒む: 読めないビットマップは `End`
/// - 後: 矩形の画素の生の値 (外は `None`) @test(sake::guests imageextra::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 座標はどの値でも (外は `None`)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Hgdi, [i32; 4]) -> Result<Vec<Option<u32>>, End>)]
pub(super) fn strip_pixels(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bitmap: Hgdi, area: [i32; 4]) -> Result<Vec<Option<u32>>, End> {
    draw::strip_pixels(&mut ctx.on::<Gdi>(), api, bitmap, area)
}

/// [`draw::edit_strip`] を頼む。
///
/// # 契約
/// - 拒む: 読み書きできないビットマップは `End`
/// - 後: 矩形の画素が `pixel` の値 @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 座標はどの値でも (外は変えない)
#[flux_rs::spec(fn<F>(&mut Ctx<Comctl32>, &str, Hgdi, [i32; 4], F) -> Result<(), End>)]
pub(super) fn edit_strip<F: FnMut(u32, u32, u32) -> u32>(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bitmap: Hgdi, area: [i32; 4], pixel: F) -> Result<(), End> {
    draw::edit_strip(&mut ctx.on::<Gdi>(), api, bitmap, area, pixel)
}

/// [`draw::strip_size`] を頼む。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルは `End`
/// - 後: 幅と高さ @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Hgdi) -> Result<(u32, u32), End>)]
pub(super) fn strip_size(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bitmap: Hgdi) -> Result<(u32, u32), End> {
    draw::strip_size(&ctx.on::<Gdi>(), api, bitmap)
}

/// [`draw::holds_color`] を頼む。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルは `End`
/// - 後: 色がそのまま入れば真 @test(sake::guests imageextra::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Hgdi, Rgb) -> Result<bool, End>)]
pub(super) fn holds_color(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bitmap: Hgdi, color: Rgb) -> Result<bool, End> {
    draw::holds_color(&ctx.on::<Gdi>(), api, bitmap, color)
}

/// システムの色 `index` (COLORREF)。
///
/// # 契約
/// - 後: GetSysColor の色 @test(sake::guests imageops::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表の外は 0)
pub(super) fn system_color(index: u8) -> u32 {
    sake_user32::syscolor::system_color(index).colorref()
}

/// `InitCommonControlsEx` で登録した種類 (ICC_* のビット。user32 のクラスの登録)。
///
/// # 契約
/// - 後: 登録した種類の和 @test(sake::guests commctl::the_default_host_matches_windows)
pub(super) const fn registered(ctx: &Ctx<'_, '_, Comctl32>) -> u32 {
    ctx.under().user.local.common_controls
}

/// 種類 `classes` (ICC_* のビット) のクラスを user32 に登録する。
///
/// # 契約
/// - 後: 登録した種類は `classes` @test(sake::guests sysclass::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) const fn register(ctx: &mut Ctx<'_, '_, Comctl32>, classes: u32) {
    let desk = ctx.under_mut();
    desk.user.local.common_controls = classes;
}

/// 実行ファイルの manifest がコモンコントロール版 6 を求めるか (kernel32)。
///
/// # 契約
/// - 拒む: manifest を読めなければ `End`
/// - 後: 版 6 を求めれば真 @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を読むために借りる
pub(super) fn is_version6(ctx: &mut Ctx<'_, '_, Comctl32>) -> Result<bool, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    Ok(sake::win::kernel32::manifest::common_controls(&mut Ctx::new(win, env, at))?.version6)
}
