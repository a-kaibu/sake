//! DC と領域を gdi32 に頼む所。

use super::reach::see;
use sake_num::{Absent, OrAbsent};
use sake_geom::Point;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32::{Gdi, Hgdi};
use sake_gdi32::surface::{Area, Region};
use sake_gdi32::windowed::WindowSurfaces;
use sake::win::Env;
use crate::{Hwnd, User};

/// ウィンドウの表と、gdi32 の面の表と、メモリの入口を同時に借りる。
pub(crate) fn surfaces<'c, 'e>(ctx: &'c mut Ctx<'_, 'e, User>) -> (&'c mut User, &'c mut WindowSurfaces, &'c mut Env<'e>) {
    let (user, gdi, _, env) = ctx.layers();
    (user, &mut gdi.windows, env)
}

/// ウィンドウ `hwnd` の描いた面をホストへ見せる ([`WindowSurfaces::present`])。
pub(crate) fn present(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) {
    let (_, surfaces, env) = self::surfaces(ctx);
    surfaces.present(&mut env.viewer(), hwnd);
}

/// ウィンドウ `hwnd` のクライアントへ描く DC を gdi32 に作る。描ける範囲は `system` (`None` ならそのときどきのクライアントの全体) のうち、
/// 描くときに見えている所 ([`visible_part`]。後から変わる子も追う)。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`
/// - 後: 新しいウィンドウの DC @test(sake::guests owndc::the_default_host_matches_windows) @test(sake::guests dcclip::the_default_host_matches_windows)
pub(crate) fn window_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, system: Option<Region>) -> Result<Hgdi, End> {
    let system = see(ctx, hwnd, system);
    ctx.under_mut().client_dc(hwnd, system).ok_or(End::Limit(kome::Resource::Objects))
}

/// 子 `hwnd` の非クライアントへ描く、親のウィンドウの DC。`whole` は親のクライアントの座標のウィンドウの長方形。
///
/// # 契約
/// - 拒む: 子でないウィンドウ、DC を作れなければ `End`
/// - 後: `whole` のうち、クライアントの外で親の見える所、覆う兄弟の外だけに描く DC @test(sake::guests japan::wizrich::the_japanese_host_matches_windows)
pub(crate) fn frame_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, whole: Area) -> Result<Hgdi, End> {
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(sake::win::state("枠を描く子が無い"))?;
    let crate::Family::Child { parent, .. } = window.family else { return Err(sake::win::state("子でないウィンドウの枠")) };
    let outer = user.window(parent.0).ok_or(sake::win::state("枠を描く子の親が無い"))?;
    let placed = |rect: crate::Rect| {
        let (at, size) = sake_user32_core::shapes::relative(Point { x: outer.client().left, y: outer.client().top }, rect);
        Area::at(at, size)
    };
    let seen = user.windows.child_area(parent).absent_with(Absent::Unset, || placed(outer.client()));
    let origin = Point { x: outer.client().left, y: outer.client().top };
    let system = user.windows.exposed(hwnd, Region::rect(whole.intersect(seen)).without(placed(window.client())), origin);
    ctx.under_mut().window_dc(parent, Some(system)).ok_or(End::Limit(kome::Resource::Objects))
}

/// 領域 `region` のオブジェクトを gdi32 に作る (WM_NCPAINT の wParam の更新の領域)。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きれば `Limit(Objects)`
/// - 後: 新しい領域のハンドル @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — gdi32 の状態を借りた後で止まる
pub(crate) fn region_object(ctx: &mut Ctx<'_, '_, User>, region: Region) -> Result<Hgdi, End> {
    ctx.under_mut().insert(sake_gdi32::Object::Region(region.into())).ok_or(End::Limit(kome::Resource::Objects))
}

/// 領域のオブジェクト `region` を消す (手続きが既に消していれば何もしない)。
///
/// # 契約
/// - 後: `region` が領域なら消える。他のオブジェクトは変えない @test(sake::guests fullwin::the_default_host_matches_windows)
pub(crate) fn discard_region(ctx: &mut Ctx<'_, '_, User>, region: Hgdi) {
    if matches!(ctx.under_mut().get(region), Some(sake_gdi32::Object::Region(_))) {
        ctx.under_mut().remove(region);
    }
}

/// 領域のオブジェクト `handle` の中身を `region` にする。
///
/// # 契約
/// - 後: `handle` が領域ならその中身が `region`。他のオブジェクトは変えない @test(sake::guests validate::the_default_host_matches_windows)
pub(crate) fn set_region(ctx: &mut Ctx<'_, '_, User>, handle: Hgdi, region: Region) {
    if let Some(sake_gdi32::Object::Region(slot)) = ctx.under_mut().get_mut(handle) {
        *slot = region.into();
    }
}

/// `handle` が gdi32 の領域のオブジェクトか。
///
/// # 契約
/// - 後: 領域なら真 @test(sake::guests fullwin::the_default_host_matches_windows)
pub(crate) fn is_region(ctx: &Ctx<'_, '_, User>, handle: u32) -> bool {
    ctx.under().region(Hgdi(handle)).is_some()
}

/// 領域のオブジェクト `handle` の矩形。
///
/// # 契約
/// - 拒む: 領域でなければ `None`
/// - 後: 領域の互いに重ならない矩形 @test(sake::guests validate::the_default_host_matches_windows)
pub(crate) fn region_areas(ctx: &Ctx<'_, '_, User>, handle: u32) -> Option<Vec<Area>> {
    let region = ctx.under().region(Hgdi(handle))?;
    Some(region.points().areas().to_vec())
}

/// 画面の DC を gdi32 に作る。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`
/// - 後: 新しい画面の DC @test(sake::guests screen::the_default_host_matches_windows)
pub(crate) fn screen_dc(ctx: &mut Ctx<'_, '_, User>) -> Result<Hgdi, End> {
    ctx.under_mut().screen_dc().ok_or(End::Limit(kome::Resource::Objects))
}

/// `dc` が画面の DC か。
///
/// # 契約
/// - 後: gdi32 の画面の DC なら真 @test(sake::guests screen::the_default_host_matches_windows)
pub(crate) fn is_screen_dc(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> bool {
    ctx.under().is_screen(dc)
}

/// `dc` がメモリの DC (CreateCompatibleDC) か。
///
/// # 契約
/// - 後: gdi32 のビットマップへ描く DC なら真 @test(sake::guests widewin::the_default_host_matches_windows)
pub(crate) fn is_memory_dc(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> bool {
    ctx.under().dc_ref(dc).is_some_and(|dc| dc.bitmap().is_some())
}

/// gdi32 のビットマップ `bitmap` の幅と高さ ([`sake_gdi32::Bitmap::size`])。
///
/// # 契約
/// - 拒む: ビットマップでなければ `None`
/// - 後: ビットマップの幅と高さ (画素) @test(sake::guests dialog::the_default_host_matches_windows)
pub(crate) fn bitmap_size(ctx: &Ctx<'_, '_, User>, bitmap: Hgdi) -> Option<(u32, u32)> {
    ctx.under().bitmap(bitmap).map(sake_gdi32::Bitmap::size)
}

/// `dc` が CreateDCA の表示の装置の DC なら、その段階。
///
/// # 契約
/// - 拒む: CreateDCA で作った DC でなければ `None`
/// - 後: gdi32 が覚えるその DC の段階 @test(sake::guests createdc::the_default_host_matches_windows)
pub(crate) fn display_dc(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Option<sake_gdi32::display::Display> {
    ctx.under().display(dc)
}

/// CreateDCA の表示の装置の DC を ReleaseDC の後の段階にする (DC は残す)。
///
/// # 契約
/// - 後: その DC の段階が `Released` @test(sake::guests createdc::the_default_host_matches_windows)
pub(crate) fn release_display_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    ctx.under_mut().release_display(dc);
}

/// DC を gdi32 から消す。
///
/// # 契約
/// - 後: DC が無い。あって消したなら真 @test(sake::guests owndc::the_default_host_matches_windows)
#[must_use]
pub(crate) fn remove_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) -> bool {
    ctx.under_mut().remove(dc).is_some()
}

/// 手続きに渡した DC を gdi32 から消す。ゲストが手続きの中で DC を消していれば何もしない (どちらでも DC は無くなる)。
///
/// # 契約
/// - 後: DC が無い @test(sake::guests owndc::the_default_host_matches_windows)
pub(crate) fn discard_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    ctx.under_mut().remove(dc);
}

/// ウィンドウの DC の描く先を `hwnd` に、描ける範囲を `system` (`None` ならそのときどきのクライアントの全体) にする。描くときに見えている所で
/// さらに狭める ([`window_dc`] と同じ)。
///
/// # 契約
/// - 拒む: そういう DC が無ければ内部の不変条件の違反
/// - 後: DC の描く先が `hwnd`、描ける範囲が `system`。選んだものと属性は変えない @test(sake::guests owndc::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
pub(crate) fn aim_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, hwnd: Hwnd, system: Option<Region>) -> Result<(), End> {
    let system = see(ctx, hwnd, system);
    ctx.under_mut().aim(dc, hwnd, system).ok_or(sake::win::state("ウィンドウの DC が無い"))
}

/// 幅と高さ `size` の、描きためるメモリ DC ([`sake_gdi32::Gdi::buffer`])。
///
/// # 契約
/// - 拒む: 番号が尽きれば `Limit(Objects)`
/// - 後: 新しいメモリ DC @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — ビットマップを登録した後で番号が尽きる
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Hgdi, End>)]
pub(crate) fn buffer(ctx: &mut Ctx<'_, '_, User>, (width, height): (u32, u32)) -> Result<Hgdi, End> {
    ctx.under_mut().buffer(sake_geom::Size { width, height }).ok_or(End::Limit(kome::Resource::Objects))
}

/// [`buffer`] の DC の原点を `at` にする。
///
/// # 契約
/// - 後: DC の原点が `at` @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, Point<i32>))]
pub(crate) fn move_origin(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, at: Point<i32>) {
    ctx.under_mut().move_origin(dc, at);
}

/// [`buffer`] の大きさ `size` の DC から、`hole` を抜く ([`sake_gdi32::Gdi::hollow`])。
///
/// # 契約
/// - 後: DC の切り取りが、全体から `hole` を抜いた領域 @test(sake::guests japan::wizmemo::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, (u32, u32), Area))]
pub(crate) fn hollow(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, size: (u32, u32), hole: Area) {
    ctx.under_mut().hollow(dc, sake_geom::Size { width: size.0, height: size.1 }, hole);
}

/// [`buffer`] の DC の画素が全て `color` か。
///
/// # 契約
/// - 後: 全て `color` なら真 @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[must_use]
pub(crate) fn plain(ctx: &Ctx<'_, '_, User>, dc: Hgdi, color: sake_gdi32::surface::Rgb) -> bool {
    ctx.under().plain(dc, color)
}

/// [`buffer`] の DC `from` の `size` の画素を DC `to` へ写す。
///
/// # 契約
/// - 拒む: [`sake_gdi32::drawnbuffer::show_buffer`] の拒むもの
/// - 後: `to` の切り抜きの中が `from` の画素 @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, Hgdi, (u32, u32)) -> Result<(), End>)]
pub(crate) fn show_buffer(ctx: &mut Ctx<'_, '_, User>, to: Hgdi, from: Hgdi, size: (u32, u32)) -> Result<(), End> {
    sake_gdi32::drawnbuffer::show_buffer(&mut ctx.on::<Gdi>(), to, from, sake_geom::Size { width: size.0, height: size.1 })
}

/// [`buffer`] の DC とそのビットマップを消す。
///
/// # 契約
/// - 後: DC もビットマップも無い @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
pub(crate) fn discard_buffer(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    ctx.under_mut().discard_buffer(dc);
}
