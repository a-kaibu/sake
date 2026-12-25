//! user32 が他の DLL とプロセス全体に頼むこと。user32 の処理の関数が自分の状態 ([`super::User`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use kome::IoOutcome;

use crate::end::End;
use crate::host::HostPath;
use crate::win::kernel32::file::{Started, Unstarted, Writers};
use crate::win::kernel32::folders::{Chars, Named};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::colorref::ColorRef;
use crate::win::gdi32::regions::{Mode, combine_scanline};
use crate::win::gdi32::surface::{Area, Region};
use crate::win::gdi32::windowed::WindowSurfaces;
use crate::win::Env;
use crate::win::abi::{self, Guest};
use crate::win::kernel32::global;
use crate::win::kernel32::manifest::{self, CommonControls};
use crate::win::ole32::flow;

use super::{Hwnd, User};

/// 空でない字の並びを gdi32 で測った。その測り方が最後のエラーを 0 にするなら、0 にする。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: [`crate::win::gdi32::Gdi::measured`] が真なら最後のエラーが 0 @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測ったと覚えた後で止まる
pub(super) fn text_measured(ctx: &mut Ctx<'_, '_, User>) -> Result<(), End> {
    if ctx.whole().0.shared.gdi32.measured(false) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// ウィンドウの表と、gdi32 の面の表と、メモリの入口を同時に借りる。
pub(super) const fn surfaces<'c, 'e>(ctx: &'c mut Ctx<'_, 'e, User>) -> (&'c mut User, &'c mut WindowSurfaces, &'c mut Env<'e>) {
    let (win, env) = ctx.whole();
    (&mut win.shared.user32, &mut win.shared.gdi32.windows, env)
}

/// ウィンドウ `hwnd` の描いた面をホストへ見せる ([`WindowSurfaces::present`])。
pub(super) fn present(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) {
    let (_, surfaces, env) = self::surfaces(ctx);
    surfaces.present(env, hwnd);
}

/// ウィンドウ `hwnd` の DC の描ける範囲: `system` (`None` ならクライアントの全体) を [`uncovered`] で狭める。狭める物が無ければ
/// `system` のまま (`None` ならそのときどきのクライアントの全体)。
/// WS_CLIPCHILDREN のウィンドウなら、そこから見える子の長方形を除く。
///
/// # 契約
/// - 拒む: なし (`None` は狭めない答え)
/// - 後: 子か、見える子のある WS_CLIPCHILDREN のウィンドウなら [`uncovered`]、他は `system` @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests formshow::the_default_host_matches_windows)
fn drawable(user: &User, hwnd: Hwnd, system: Option<Region>) -> Option<Region> {
    let Some(window) = user.window(hwnd.0) else { return system };
    let clipped = window.style & super::frame::WS_CLIPCHILDREN != 0 && window.children.iter().any(|child| user.window(child.0).is_some_and(super::Window::visible));
    if system.is_none() && !clipped && user.child_area(hwnd).is_none() {
        return None;
    }
    let (width, height) = window.client().size();
    let whole = || Region::rect(Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(height) });
    Some(uncovered(user, hwnd, system.unwrap_or_else(whole)))
}

/// `region` (ウィンドウ `hwnd` のクライアントの座標) のうち、子なら見えている所 ([`User::child_area`])、WS_CLIPCHILDREN のウィンドウなら
/// 見える子の下を除いた所 (Windows 実機 guest/formshow.golden: クライアントを覆う子のあるフォームには WM_PAINT は来るが、rcPaint は空)。
///
/// # 契約
/// - 後: 子なら `region` と見えている所の重なり、他は `region`。WS_CLIPCHILDREN があれば、そこから見える子のウィンドウの長方形を除いた残り @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests formshow::the_default_host_matches_windows)
pub(super) fn uncovered(user: &User, hwnd: Hwnd, region: Region) -> Region {
    let mut left = match user.child_area(hwnd) {
        Some(area) => region.intersect(area),
        None => region,
    };
    let Some(window) = user.window(hwnd.0).filter(|window| window.style & super::frame::WS_CLIPCHILDREN != 0) else { return left };
    let (x, y) = (i64::from(window.client().left), i64::from(window.client().top));
    for child in window.children.iter().filter_map(|child| user.window(child.0)).filter(|child| child.visible()) {
        let covered = Region::rect(super::grow::area(child.window)).offset(x.wrapping_neg(), y.wrapping_neg());
        left = combine_scanline(left.areas(), covered.areas(), Mode::Diff);
    }
    left
}

/// ウィンドウ `hwnd` へ描く DC を gdi32 に作る。描ける範囲は `system` (`None` ならそのときどきのクライアントの全体。[`drawable`] で子の見える所に狭める)。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`
/// - 後: 新しいウィンドウの DC @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
pub(super) fn window_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, system: Option<Region>) -> Result<Hgdi, End> {
    let system = drawable(ctx.dll(), hwnd, system);
    let (win, _) = ctx.whole();
    win.shared.gdi32.window_dc(hwnd, system).ok_or(End::Limit(kome::Resource::Objects))
}

/// 子 `hwnd` の非クライアントへ描く、親のウィンドウの DC。`whole` は親のクライアントの座標のウィンドウの長方形。
///
/// # 契約
/// - 拒む: 子でないか、他の見える兄弟と重なる (重なり方を測っていない) ウィンドウ、DC を作れなければ `End`
/// - 後: `whole` のうち、クライアントの外で親の見える所だけに描く DC @test(sake::wizard wizrich_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
pub(super) fn frame_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, whole: Area) -> Result<Hgdi, End> {
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(crate::win::state("枠を描く子が無い"))?;
    let super::Family::Child { parent, .. } = window.family else { return Err(crate::win::state("子でないウィンドウの枠")) };
    let outer = user.window(parent.0).ok_or(crate::win::state("枠を描く子の親が無い"))?;
    let placed = |rect: super::Rect| {
        let (width, height) = rect.size();
        let left = i64::from(rect.left).saturating_sub(i64::from(outer.client().left));
        let top = i64::from(rect.top).saturating_sub(i64::from(outer.client().top));
        Area::at(left, top, i64::from(width), i64::from(height))
    };
    for child in outer.children.iter().filter(|child| **child != hwnd) {
        if user.window(child.0).is_some_and(|child| child.visible() && !placed(child.window).intersect(whole).is_empty()) {
            return Err(crate::win::api::unsupported("WM_NCPAINT", crate::win::cases::User32Case::UnmeasuredControlFace));
        }
    }
    let seen = match user.child_area(parent) {
        Some(area) => area,
        None => placed(outer.client()),
    };
    let system = Region::rect(whole.intersect(seen)).without(placed(window.client()));
    let (win, _) = ctx.whole();
    win.shared.gdi32.window_dc(parent, Some(system)).ok_or(End::Limit(kome::Resource::Objects))
}

/// 領域 `region` のオブジェクトを gdi32 に作る (WM_NCPAINT の wParam の更新の領域)。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きれば `Limit(Objects)`
/// - 後: 新しい領域のハンドル @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りた後で止まる
pub(super) fn region_object(ctx: &mut Ctx<'_, '_, User>, region: Region) -> Result<Hgdi, End> {
    let (win, _) = ctx.whole();
    win.shared.gdi32.insert(crate::win::gdi32::Object::Region(region.into())).ok_or(End::Limit(kome::Resource::Objects))
}

/// 領域のオブジェクト `region` を消す (手続きが既に消していれば何もしない)。
///
/// # 契約
/// - 後: `region` が領域なら消える。他のオブジェクトは変えない @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn discard_region(ctx: &mut Ctx<'_, '_, User>, region: Hgdi) {
    let (win, _) = ctx.whole();
    if matches!(win.shared.gdi32.get(region), Some(crate::win::gdi32::Object::Region(_))) {
        win.shared.gdi32.remove(region);
    }
}

/// 領域のオブジェクト `handle` の中身を `region` にする。
///
/// # 契約
/// - 後: `handle` が領域ならその中身が `region`。他のオブジェクトは変えない @test(sake::guests validate::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn set_region(ctx: &mut Ctx<'_, '_, User>, handle: Hgdi, region: Region) {
    let (win, _) = ctx.whole();
    if let Some(crate::win::gdi32::Object::Region(slot)) = win.shared.gdi32.get_mut(handle) {
        *slot = region.into();
    }
}

/// `handle` が gdi32 の領域のオブジェクトか。
///
/// # 契約
/// - 後: 領域なら真 @test(sake::guests fullwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn is_region(ctx: &Ctx<'_, '_, User>, handle: u32) -> bool {
    ctx.view().shared.gdi32.region(Hgdi(handle)).is_some()
}

/// 領域のオブジェクト `handle` の矩形。
///
/// # 契約
/// - 拒む: 領域でなければ `None`
/// - 後: 領域の互いに重ならない矩形 @test(sake::guests validate::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn region_areas(ctx: &Ctx<'_, '_, User>, handle: u32) -> Option<Vec<Area>> {
    let region = ctx.view().shared.gdi32.region(Hgdi(handle))?;
    Some(region.points().areas().to_vec())
}

/// 画面の DC を gdi32 に作る。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`
/// - 後: 新しい画面の DC @test(sake::guests screen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
pub(super) fn screen_dc(ctx: &mut Ctx<'_, '_, User>) -> Result<Hgdi, End> {
    let (win, _) = ctx.whole();
    win.shared.gdi32.screen_dc().ok_or(End::Limit(kome::Resource::Objects))
}

/// `dc` が画面の DC か。
///
/// # 契約
/// - 後: gdi32 の画面の DC なら真 @test(sake::guests screen::the_default_host_matches_windows)
pub(super) fn is_screen_dc(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> bool {
    ctx.view().shared.gdi32.is_screen(dc)
}

/// `dc` がメモリの DC (CreateCompatibleDC) か。
///
/// # 契約
/// - 後: gdi32 のビットマップへ描く DC なら真 @test(sake::guests widewin::the_default_host_matches_windows)
pub(super) fn is_memory_dc(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> bool {
    ctx.view().shared.gdi32.dc_ref(dc).is_some_and(|dc| dc.bitmap().is_some())
}

/// gdi32 のビットマップ `bitmap` の幅と高さ ([`crate::win::gdi32::Bitmap::size`])。
///
/// # 契約
/// - 拒む: ビットマップでなければ `None`
/// - 後: ビットマップの幅と高さ (画素) @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn bitmap_size(ctx: &Ctx<'_, '_, User>, bitmap: Hgdi) -> Option<(u32, u32)> {
    ctx.view().shared.gdi32.bitmap(bitmap).map(crate::win::gdi32::Bitmap::size)
}

/// `dc` が CreateDCA の表示の装置の DC なら、その段階。
///
/// # 契約
/// - 拒む: CreateDCA で作った DC でなければ `None`
/// - 後: gdi32 が覚えるその DC の段階 @test(sake::guests createdc::the_default_host_matches_windows)
pub(super) fn display_dc(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Option<crate::win::gdi32::display::Display> {
    ctx.view().shared.gdi32.display(dc)
}

/// CreateDCA の表示の装置の DC を ReleaseDC の後の段階にする (DC は残す)。
///
/// # 契約
/// - 後: その DC の段階が `Released` @test(sake::guests createdc::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn release_display_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.release_display(dc);
}

/// DC を gdi32 から消す。
///
/// # 契約
/// - 後: DC が無い。あって消したなら真 @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
#[must_use]
pub(super) fn remove_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) -> bool {
    let (win, _) = ctx.whole();
    win.shared.gdi32.remove(dc).is_some()
}

/// 手続きに渡した DC を gdi32 から消す。ゲストが手続きの中で DC を消していれば何もしない (どちらでも DC は無くなる)。
///
/// # 契約
/// - 後: DC が無い @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn discard_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.remove(dc);
}

/// ウィンドウの DC の描く先を `hwnd` に、描ける範囲を `system` (`None` ならそのときどきのクライアントの全体。[`drawable`] で子の見える所に狭める) にする。
///
/// # 契約
/// - 拒む: そういう DC が無ければ内部の不変条件の違反
/// - 後: DC の描く先が `hwnd`、描ける範囲が `system`。選んだものと属性は変えない @test(sake::guests owndc::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
pub(super) fn aim_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, hwnd: Hwnd, system: Option<Region>) -> Result<(), End> {
    let system = drawable(ctx.dll(), hwnd, system);
    let (win, _) = ctx.whole();
    win.shared.gdi32.aim(dc, hwnd, system).ok_or(crate::win::state("ウィンドウの DC が無い"))
}

/// 大域のアトムの表 (kernel32) に名前を足す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 名前のアトム (あれば参照を一つ増やす)。番号か参照の数が尽きれば `None` @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &[u16]) -> Option<u16>)]
pub(super) fn add_atom(ctx: &mut Ctx<'_, '_, User>, name: &[u16]) -> Option<u16> {
    let (win, _) = ctx.whole();
    win.own.kernel32.atoms.add(name)
}

/// 大域のアトムの表 (kernel32) で名前を探す。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 名前のアトム @test(the_atoms_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
pub(super) fn find_atom(ctx: &Ctx<'_, '_, User>, name: &[u16]) -> Option<u16> {
    ctx.view().own.kernel32.atoms.find(name)
}

/// 大域のアトムの表 (kernel32) のアトムの参照を一つ減らす。
///
/// # 契約
/// - 後: 参照が減る。0 になれば消える @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u16))]
pub(super) fn delete_atom(ctx: &mut Ctx<'_, '_, User>, atom: u16) {
    let (win, _) = ctx.whole();
    win.own.kernel32.atoms.delete(atom);
}

/// 壊したウィンドウのプロパティの、名前で付けたものの大域のアトムを放す ([`super::atoms::release_props`])。
///
/// # 契約
/// - 後: 名前で付けたプロパティごとに、そのアトムの参照の数を一つ減らす @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<User>, &[super::atoms::Prop]))]
pub(super) fn release_props(ctx: &mut Ctx<'_, '_, User>, props: &[super::atoms::Prop]) {
    let (win, _) = ctx.whole();
    super::atoms::release_props(&mut win.own.kernel32.atoms, props);
}

/// gdi32 の DC `dc` でクライアント (`width` × `height`) をクラスのブラシ `brush` (ハンドルか、システムの色の番号 + 1) で塗る (WM_ERASEBKGND の既定の処理)。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::erase_background`] の拒むもの
/// - 後: システムの色の番号 + 1 ならその色で、他は [`crate::win::gdi32::erase_background`] と同じ @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`crate::win::gdi32::erase_background`] に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, crate::win::gdi32::ClassBrush, i32, i32) -> Result<(), End>)]
pub(super) fn erase_background(ctx: &mut Ctx<'_, '_, User>, dc: u32, brush: crate::win::gdi32::ClassBrush, width: i32, height: i32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::erase_background(&mut Ctx::new(win, env, at), dc, brush, width, height)
}

/// 色 `colors` (白か黒) の白黒の装置のビットマップを gdi32 に作る (GetIconInfo)。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::device::insert_mono`] の拒むもの
/// - 後: 新しいビットマップのハンドル @test(sake::guests iconinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさはカーソルを作ったときに確かめた値を写すだけ
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, Vec<crate::win::gdi32::surface::Rgb>) -> Result<u32, End>)]
pub(super) fn mono_bitmap(ctx: &mut Ctx<'_, '_, User>, width: u32, height: u32, colors: Vec<crate::win::gdi32::surface::Rgb>) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::device::insert_mono(&mut Ctx::new(win, env, at), width, height, colors)
}

/// システムのカーソルの色の面の写しのビットマップを gdi32 に作る (GetIconInfo)。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::artwork::insert_artwork`] の拒むもの
/// - 後: 新しいビットマップのハンドル @test(sake::guests iconinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさは呼ぶ側の表の値 (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<u32, End>)]
pub(super) fn artwork_bitmap(ctx: &mut Ctx<'_, '_, User>, width: u32, height: u32) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::artwork::insert_artwork(&mut Ctx::new(win, env, at), width, height)
}

/// 詰めた DIB から読んだ画素 `pixels` の 32 ビットの装置のビットマップを gdi32 に作る (LoadBitmapA)。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::device::insert_packed`] の拒むもの
/// - 後: 新しいビットマップのハンドル @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: 大きさは `packed::header_of` が作ったもの (16M 画素以下)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, crate::win::gdi32::packed::Pixels) -> Result<u32, End>)]
pub(super) fn packed_bitmap(ctx: &mut Ctx<'_, '_, User>, width: u32, height: u32, pixels: crate::win::gdi32::packed::Pixels) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::device::insert_packed(&mut Ctx::new(win, env, at), width, height, pixels)
}

/// 互換層の関数 `name` (DLL `dll` の表の行) の境界の入口のアドレス (無ければ作る)。
///
/// # 契約
/// - 拒む: 表に無い関数か、入口が尽きれば内部の不変条件の違反
/// - 後: その関数の入口のアドレス (同じ関数は同じ入口) @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<User>, crate::win::api::Dll, &str) -> Result<u32, End>)]
pub(super) fn api_gate(ctx: &mut Ctx<'_, '_, User>, dll: crate::win::api::Dll, name: &str) -> Result<u32, End> {
    let spec = ctx.core().leaves.find(dll, name).ok_or(crate::win::state("表に無いシステムのクラスの手続き"))?;
    let (win, _) = ctx.whole();
    win.gate_address(crate::win::GateTarget::Api(spec)).ok_or(crate::win::state("境界の入口が尽きた"))
}

/// comctl32 を読み込んだか (import したか LoadLibrary で読んだ。msctls_progress32 などのクラスはその時に登録される)。
///
/// # 契約
/// - 後: comctl32 を import したか読み込んでいれば真 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub(super) fn comctl32_loaded(ctx: &Ctx<'_, '_, User>) -> bool {
    table_loaded(ctx, "comctl32")
}

/// 表の DLL `stem` を import したか読み込んだままか ([`crate::win::Windows::table_loaded`])。
///
/// # 契約
/// - 後: [`crate::win::Windows::table_loaded`] と同じ @test(sake::guests richedit::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub(super) fn table_loaded(ctx: &Ctx<'_, '_, User>, stem: &str) -> bool {
    ctx.view().table_loaded(stem)
}

/// ダイアログのテンプレートの書体のフォントを gdi32 に作る ([`crate::win::gdi32::Gdi::dialog_font`])。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 新しいフォントのハンドル @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる (オブジェクトの表には足さない)
///
/// 篩型で絞らない: 高さと太さはどの値でも (LOGFONTA の欄に写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, i32, Option<u16>, &[u8]) -> Result<Hgdi, End>)]
pub(super) fn dialog_font(ctx: &mut Ctx<'_, '_, User>, height: i32, weight: Option<u16>, face: &[u8]) -> Result<Hgdi, End> {
    let code_page = ctx.core().code_page;
    let (win, _) = ctx.whole();
    win.shared.gdi32.dialog_font(height, weight, face, code_page).ok_or(End::Limit(kome::Resource::Objects))
}

/// フォント `font` のダイアログの基準の単位 ([`crate::win::gdi32::Gdi::base_units`])。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::Gdi::base_units`] の拒むもの
/// - 後: [`crate::win::gdi32::Gdi::base_units`] と同じ @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi) -> Result<(i32, i32), crate::win::gdi32::text::font::BaseUnitsError>)]
pub(super) fn base_units(ctx: &mut Ctx<'_, '_, User>, font: Hgdi) -> Result<(i32, i32), crate::win::gdi32::text::font::BaseUnitsError> {
    let (win, _) = ctx.whole();
    win.shared.gdi32.base_units(font)
}

/// フォント `font` を選んだ Edit の、文字の左の余白 ([`crate::win::gdi32::Gdi::edit_margin`])。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::Gdi::edit_margin`] の拒むもの
/// - 後: [`crate::win::gdi32::Gdi::edit_margin`] と同じ @test(sake::guests dxmenuja::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn edit_margin(ctx: &Ctx<'_, '_, User>, font: Hgdi) -> Result<i32, crate::win::gdi32::text::font::BaseUnitsError> {
    ctx.view().shared.gdi32.edit_margin(font)
}

/// フォント `font` (0 なら DC を作ったときのフォント) の LOGFONTA ([`crate::win::gdi32::Gdi::logfont_of`])。
///
/// # 契約
/// - 拒む: 生きたフォントでなければ `None`
/// - 後: [`crate::win::gdi32::Gdi::logfont_of`] と同じ @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn logfont(ctx: &Ctx<'_, '_, User>, font: Hgdi) -> Option<[u8; 60]> {
    ctx.view().shared.gdi32.logfont_of(font)
}

/// gdi32 のフォント `font` を消す (DeleteObject と同じく、消したフォントの印を残す)。
///
/// # 契約
/// - 後: 生きたフォントなら消した印にする。他は何もしない @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi))]
pub(super) fn delete_font(ctx: &mut Ctx<'_, '_, User>, font: Hgdi) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.keep_deleted(font);
}

/// 流れ `stream` の、位置から終わりまでのバイト (ole32 の流れの表)。
///
/// # 契約
/// - 拒む: ole32 の [`flow::rest`] の拒むものは `End`
/// - 後: CreateStreamOnHGlobal の流れなら位置から終わりまでのバイトで、位置は終わりへ進む。他は None @test(sake::webpage the_page_follows_its_window)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`flow::rest`] に従う
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Option<Vec<u8>>, End>)]
pub(super) fn rest_of_stream(ctx: &mut Ctx<'_, '_, User>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    flow::rest(&mut Ctx::new(win, env, at), api, stream)
}

/// DC `dc` の選んだフォントでの文字列 `bytes` の幅と、文字の高さ ([`crate::win::gdi32::text::extent::size`])。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::text::extent::size`] の拒むもの
/// - 後: 文字列の幅と tmHeight @test(sake::guests drawtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32, &[u8]) -> Result<(i32, i32), End>)]
pub(super) fn text_extent(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32, bytes: &[u8]) -> Result<(i32, i32), End> {
    crate::win::gdi32::text::extent::size(&ctx.view().shared.gdi32, api, dc, bytes)
}

/// DC に選んだフォントの文字の列の高さと平均の幅 ([`crate::win::gdi32::text::extent::cell`])。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの
/// - 後: tmHeight と tmAveCharWidth @test(sake::wizard drawcalc_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<(i32, i32), End>)]
pub(super) fn text_cell(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32) -> Result<(i32, i32), End> {
    crate::win::gdi32::text::extent::cell(&ctx.view().shared.gdi32, api, dc)
}

/// DC に選んだフォントの文字 `unit` の幅 ([`crate::win::gdi32::text::extent::letter`])。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの
/// - 後: 画素の数 @test(sake::wizard drawcalc_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルと文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32, u16) -> Result<i32, End>)]
pub(super) fn text_letter(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32, unit: u16) -> Result<i32, End> {
    crate::win::gdi32::text::extent::letter(&ctx.view().shared.gdi32, api, dc, ctx.core().code_page, unit)
}

/// 既定のフォントの文字の列の高さと、文字 `letters` ごとの幅 ([`crate::win::gdi32::text::extent::stock`])。
///
/// # 契約
/// - 拒む: コードページに無い文字と、制御文字は `None`
/// - 後: 高さと、文字と同じ数の幅 @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &[u16]) -> Option<(i32, Vec<i32>)>)]
pub(super) fn stock_text(ctx: &Ctx<'_, '_, User>, letters: &[u16]) -> Option<(i32, Vec<i32>)> {
    crate::win::gdi32::text::extent::stock(ctx.core().code_page, letters)
}

/// `font` が、画素を測っていない DEFAULT_GUI_FONT か。
///
/// # 契約
/// - 後: GetStockObject(DEFAULT_GUI_FONT) のハンドルなら真 @test(sake::wizard rich20ja_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> bool)]
pub(super) fn is_gui_font(ctx: &Ctx<'_, '_, User>, font: u32) -> bool {
    /// DEFAULT_GUI_FONT。
    const INDEX: u32 = 17;
    ctx.view().shared.gdi32.stock(INDEX).is_some_and(|stock| stock.0 == font)
}

/// Global のブロック `handle` の中身の場所とバイト (kernel32 のブロックの表)。
///
/// # 契約
/// - 拒む: Global のブロックでない手、捨てたブロックは `Unsupported`。読めなければ内部の不変条件の違反 (ヒープのブロックは読める)
/// - 後: 中身の場所と、頼まれた大きさの全てのバイト @test(sake::guests clipboard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 手はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<(u32, Vec<u8>), End>)]
pub(super) fn global_bytes(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: u32) -> Result<(u32, Vec<u8>), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let mut kernel = Ctx::new(win, env, at);
    let (start, size) = global::block_contents(&kernel, api, handle)?;
    let len = usize::try_from(size).map_err(|_| crate::win::state("ブロックの大きさ"))?;
    let bytes = abi::read_vec(kernel.process(), kernel.env(), crate::guest::Va::new(start), len).or_fault()?.map_err(|_| crate::win::state("Global のブロックを読めない"))?;
    Ok((start, bytes))
}

/// Global のブロック `handle` が動かせるブロックか。
///
/// # 契約
/// - 拒む: Global のブロックでない手は `Unsupported`
/// - 後: GMEM_MOVEABLE で取ったブロックなら真 @test(sake::guests clipboard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックの表は変えない
///
/// 篩型で絞らない: 手はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<bool, End>)]
pub(super) fn global_moveable(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: u32) -> Result<bool, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::is_moveable(&Ctx::new(win, env, at), api, handle)
}

/// `len` バイトの動かせる Global のブロックを取る。
///
/// # 契約
/// - 拒む: ヒープを足す途中で止まれば `End`
/// - 後: 手と中身の場所。取れなければ `None` @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープを足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (取れなければ `None`)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, usize) -> Result<Option<(u32, u32)>, End>)]
pub(super) fn alloc_global(ctx: &mut Ctx<'_, '_, User>, api: &'static str, len: usize) -> Result<Option<(u32, u32)>, End> {
    let Ok(size) = u32::try_from(len) else { return Ok(None) };
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::alloc_moveable(&mut Ctx::new(win, env, at), api, size)
}

/// Global のブロック `handle` を GlobalFree と同じく解放する。
///
/// # 契約
/// - 拒む: Global のブロックでない手 (ゲストがもう解放した) は `Unsupported`
/// - 後: ブロックを解放した。最後のエラーは変えない @test(sake::guests clipboard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確かめた後で解放の途中で止まる
///
/// 篩型で絞らない: 手はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<(), End>)]
pub(super) fn free_global(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::free_block(&mut Ctx::new(win, env, at), api, handle)
}

/// システムの色の番号 `index` のブラシのハンドル。
///
/// # 契約
/// - 後: 番号ごとに同じ、DeleteObject で消えないブラシ @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番号はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u8) -> u32)]
pub(super) fn system_brush(ctx: &mut Ctx<'_, '_, User>, index: u8) -> u32 {
    let (win, _) = ctx.whole();
    win.shared.gdi32.system_brush(index, super::syscolor::system_color(index)).0
}

/// 幅と高さ `size` の、描きためるメモリ DC ([`crate::win::gdi32::Gdi::buffer`])。
///
/// # 契約
/// - 拒む: 番号が尽きれば `Limit(Objects)`
/// - 後: 新しいメモリ DC @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを登録した後で番号が尽きる
///
/// 篩型で絞らない: 大きさはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Hgdi, End>)]
pub(super) fn buffer(ctx: &mut Ctx<'_, '_, User>, (width, height): (u32, u32)) -> Result<Hgdi, End> {
    let (win, _) = ctx.whole();
    win.shared.gdi32.buffer(width, height).ok_or(End::Limit(kome::Resource::Objects))
}

/// [`buffer`] の DC の原点を `at` にする。
///
/// # 契約
/// - 後: DC の原点が `at` @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 位置はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, (i32, i32)))]
pub(super) fn move_origin(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, at: (i32, i32)) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.move_origin(dc, at);
}

/// [`buffer`] の大きさ `size` の DC から、`hole` を抜く ([`crate::win::gdi32::Gdi::hollow`])。
///
/// # 契約
/// - 後: DC の切り取りが、全体から `hole` を抜いた領域 @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 大きさはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, (u32, u32), Area))]
pub(super) fn hollow(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, size: (u32, u32), hole: Area) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.hollow(dc, size, hole);
}

/// [`buffer`] の DC の画素が全て `color` か。
///
/// # 契約
/// - 後: 全て `color` なら真 @test(sake::wizard wizpaint_matches_japanese_windows)
#[must_use]
pub(super) fn plain(ctx: &Ctx<'_, '_, User>, dc: Hgdi, color: crate::win::gdi32::surface::Rgb) -> bool {
    ctx.view().shared.gdi32.plain(dc, color)
}

/// [`buffer`] の DC `from` の `size` の画素を DC `to` へ写す。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::drawnbuffer::show_buffer`] の拒むもの
/// - 後: `to` の切り抜きの中が `from` の画素 @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, Hgdi, (u32, u32)) -> Result<(), End>)]
pub(super) fn show_buffer(ctx: &mut Ctx<'_, '_, User>, to: Hgdi, from: Hgdi, size: (u32, u32)) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::drawnbuffer::show_buffer(&mut Ctx::new(win, env, at), to, from, size)
}

/// [`buffer`] の DC とそのビットマップを消す。
///
/// # 契約
/// - 後: DC もビットマップも無い @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
pub(super) fn discard_buffer(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.discard_buffer(dc);
}

/// ブラシ `brush` の単色。
///
/// # 契約
/// - 拒む: ブラシでないか単色でないか、番号の色なら `None`
/// - 後: ブラシの色 @test(sake::wizard wizpaint_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Option<crate::win::gdi32::surface::Rgb>)]
pub(super) fn solid_brush(ctx: &Ctx<'_, '_, User>, brush: u32) -> Option<crate::win::gdi32::surface::Rgb> {
    ctx.view().shared.gdi32.plain_brush(Hgdi(brush))
}

/// DC `dc` に WM_SETFONT のフォント `font` を選ぶ (0 は選ばない)。
///
/// # 契約
/// - 後: `font` が 0 でなければ DC のフォントが `font` @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ハンドルはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, u32))]
pub(super) fn select_font(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, font: u32) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.control_font(dc, font);
}

/// DC `dc` の文字の色と背景の色 (COLORREF)。
///
/// # 契約
/// - 拒む: DC でなければ `None`
/// - 後: 文字の色と背景の色 @test(sake::guests ctlpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn dc_colors(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Option<(ColorRef, ColorRef)> {
    ctx.view().shared.gdi32.control_colors(dc)
}

/// DC `dc` が文字の背景を塗らないようにする ([`crate::win::gdi32::Gdi::leave_background`])。
///
/// # 契約
/// - 後: DC があれば背景の塗り方が TRANSPARENT @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi))]
pub(super) fn leave_background(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    ctx.whole().0.shared.gdi32.leave_background(dc);
}

/// 左上を基準に描く DC `dc` の、文字の色と、背景を塗るならその色。
///
/// # 契約
/// - 拒む: DC でないか、TA_* の印のある DC は `None`
/// - 後: 文字の色と背景の色 @test(sake::wizard drawpanel_matches_japanese_windows) @test(sake::wizard wizlist_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi) -> Option<(crate::win::gdi32::surface::Rgb, Option<crate::win::gdi32::surface::Rgb>)>)]
pub(super) fn text_colors(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Option<(crate::win::gdi32::surface::Rgb, Option<crate::win::gdi32::surface::Rgb>)> {
    ctx.view().shared.gdi32.text_colors(dc)
}

/// DC `dc` の文字の色と背景の色を替える。DC でなければ何もしない。
///
/// # 契約
/// - 後: DC の文字の色が `text`、背景の色が `background` @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 色はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, crate::win::gdi32::surface::Rgb, crate::win::gdi32::surface::Rgb))]
pub(super) fn set_dc_colors(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, text: crate::win::gdi32::surface::Rgb, background: crate::win::gdi32::surface::Rgb) {
    let (win, _) = ctx.whole();
    win.shared.gdi32.set_control_colors(dc, ColorRef::of(text), ColorRef::of(background));
}

/// DC `dc` の選んだフォントでの、文字列の寸法 ([`crate::win::gdi32::look::text_size`])。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::look::text_size`] の拒むもの
/// - 後: その答え @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
pub(super) fn text_size(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8]) -> Result<crate::win::gdi32::look::TextSize, End> {
    crate::win::gdi32::look::text_size(&ctx.view().shared.gdi32, dc.0, text)
}

/// DC `dc` にコントロールの絵 `ops` を描く ([`crate::win::gdi32::look::draw`])。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::look::draw`] の拒むもの
/// - 後: [`crate::win::gdi32::look::draw`] と同じ @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`crate::win::gdi32::look::draw`] に従う
///
/// 篩型で絞らない: 絵の部分の並びはどの長さでも (描くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, &[crate::win::gdi32::look::Op]) -> Result<(), End>)]
pub(super) fn draw_look(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, ops: &[crate::win::gdi32::look::Op]) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::look::draw(&mut Ctx::new(win, env, at), dc.0, ops)
}

/// 文字列 `first` と `second` の、一覧の並びの順 (kernel32 の lstrcmpiA と同じ、大文字と小文字を区別しない比べ方)。
///
/// # 契約
/// - 拒む: 並びの順を測っていないバイトがあれば `None`
/// - 後: kernel32 の並びの順 @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
pub(super) fn text_order(first: &[u8], second: &[u8], code_page: crate::run::CodePage) -> Option<core::cmp::Ordering> {
    crate::win::kernel32::sortkey::text_order(first, second, code_page)
}

/// カーソルのファイルの名前の引数 `name` (既定の ANSI コードページ) を、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前、ゲストへ誤りを返す名前 (Windows で測っていない) なら `End`
/// - 後: 道筋。読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests curfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<HostPath, crate::win::Reply>, End>)]
pub(super) fn cursor_path(ctx: &mut Ctx<'_, '_, User>, api: &'static str, name: u32) -> Result<Result<HostPath, crate::win::Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    match crate::win::kernel32::folders::read_path_in(&mut Ctx::new(win, env, at), api, name, Chars::Ansi)? {
        Named::Path(path) => Ok(Ok(path)),
        Named::Raise(reply) => Ok(Err(reply)),
        Named::Fail(_) => Err(crate::win::api::unsupported(api, crate::win::cases::User32Case::UnmeasuredCursorFileName)),
    }
}

/// 道筋 `path` のカーソルのファイル全体の読み込みを始める (kernel32 の [`read_whole`](crate::win::kernel32::file::read_whole))。
///
/// # 契約
/// - 拒む: kernel32 の `read_whole` の拒むものなら `End`
/// - 後: kernel32 の `read_whole` の答え @test(sake::guests curfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる
///
/// 篩型で絞らない: 道筋はどの値でも (記憶域へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &HostPath) -> Result<Result<Started, Unstarted>, End>)]
pub(super) fn read_cursor_file(ctx: &mut Ctx<'_, '_, User>, path: &HostPath) -> Result<Result<Started, Unstarted>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::file::read_whole::<User>(&mut Ctx::new(win, env, at), path, Writers::Refused)
}

/// 全体を読んだカーソルのファイルの要求の終端から読んだバイト (kernel32 の
/// [`whole_bytes`](crate::win::kernel32::file::whole_bytes))。
///
/// # 契約
/// - 拒む: kernel32 の `whole_bytes` の拒むものなら `End`
/// - 後: kernel32 の `whole_bytes` の答え (`expected` はファイルの表の長さ) @test(sake::guests curfile::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (切り出すだけ)
pub(super) fn whole_cursor_bytes(outcome: IoOutcome, expected: u64, data: &[u8]) -> Result<Option<&[u8]>, End> {
    crate::win::kernel32::file::whole_bytes(outcome, expected, data)
}

/// DC `dc` の長方形 (論理の左上と幅と高さ) の画素を、今の色から `pixel` の決める色に替える ([`crate::win::gdi32::control::merge`])。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::control::merge`] の拒むもの
/// - 後: [`crate::win::gdi32::control::merge`] と同じ @test(sake::guests seldir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`crate::win::gdi32::control::merge`] に従う
///
/// 篩型で絞らない: 位置と大きさはどの値でも (面の外は切る)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hgdi, ((i32, i32), (u32, u32)), F) -> Result<(), End>)]
pub(super) fn merge<F: FnMut((u32, u32), crate::win::gdi32::surface::Rgb) -> Option<crate::win::gdi32::surface::Rgb>>(ctx: &mut Ctx<'_, '_, User>, api: &'static str, dc: Hgdi, place: ((i32, i32), (u32, u32)), pixel: F) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::control::merge(&mut Ctx::new(win, env, at), api, dc, place, pixel)
}
/// WM_SETFONT で覚えたフォント `font` (0 は既定のフォント) の tmHeight。
///
/// # 契約
/// - 拒む: 寸法の決まらないフォントなら [`super::dialog::font_case`] の `End`
/// - 後: 既定のフォントは [`crate::win::gdi32::text::default_height`]、他は [`base_units`] の高さ @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<i32, End>)]
pub(super) fn font_height(ctx: &mut Ctx<'_, '_, User>, api: &'static str, font: u32) -> Result<i32, End> {
    if font == 0 {
        return Ok(crate::win::gdi32::text::default_height(ctx.core().code_page));
    }
    let (_, height) = base_units(ctx, Hgdi(font)).map_err(|error| crate::win::api::unsupported(api, super::dialog::font_case(error)))?;
    Ok(height)
}

/// 実行ファイルの manifest の求めるコモンコントロール (kernel32)。
///
/// # 契約
/// - 拒む: manifest を読めなければ `End`
/// - 後: kernel32 の読んだ答え @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を読むために借りる
pub(super) fn wanted_controls(ctx: &mut Ctx<'_, '_, User>) -> Result<CommonControls, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    manifest::common_controls(&mut Ctx::new(win, env, at))
}
