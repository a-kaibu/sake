//! user32 が他の DLL とプロセス全体に頼むこと。user32 の処理の関数が自分の状態 ([`super::User`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::Region;

use super::{Hwnd, User};

/// ウィンドウ `hwnd` へ描く DC を gdi32 に作る。描ける範囲は `system`。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`
/// - 後: 新しいウィンドウの DC @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
pub(super) fn window_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, system: Region) -> Result<Hgdi, End> {
    let (win, _) = ctx.whole();
    win.gdi32.window_dc(hwnd, system).ok_or(End::Limit(kome::Resource::Objects))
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
    win.gdi32.screen_dc().ok_or(End::Limit(kome::Resource::Objects))
}

/// `dc` が画面の DC か。
///
/// # 契約
/// - 後: gdi32 の画面の DC なら真 @test(sake::guests screen::the_default_host_matches_windows)
pub(super) fn is_screen_dc(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> bool {
    ctx.view().gdi32.is_screen(dc)
}

/// gdi32 のビットマップ `bitmap` の幅と高さ ([`crate::win::gdi32::Bitmap::size`])。
///
/// # 契約
/// - 拒む: ビットマップでなければ `None`
/// - 後: ビットマップの幅と高さ (画素) @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi) -> Option<(u32, u32)>)]
pub(super) fn bitmap_size(ctx: &Ctx<'_, '_, User>, bitmap: Hgdi) -> Option<(u32, u32)> {
    ctx.view().gdi32.bitmap(bitmap).map(crate::win::gdi32::Bitmap::size)
}

/// `dc` が CreateDCA の表示の装置の DC なら、その段階。
///
/// # 契約
/// - 拒む: CreateDCA で作った DC でなければ `None`
/// - 後: gdi32 が覚えるその DC の段階 @test(sake::guests createdc::the_default_host_matches_windows)
pub(super) fn display_dc(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Option<crate::win::gdi32::display::Display> {
    ctx.view().gdi32.display(dc)
}

/// CreateDCA の表示の装置の DC を ReleaseDC の後の段階にする (DC は残す)。
///
/// # 契約
/// - 後: その DC の段階が `Released` @test(sake::guests createdc::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn release_display_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    let (win, _) = ctx.whole();
    win.gdi32.release_display(dc);
}

/// DC を gdi32 から消す。
///
/// # 契約
/// - 後: DC が無い。あって消したなら真 @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
#[must_use]
pub(super) fn remove_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) -> bool {
    let (win, _) = ctx.whole();
    win.gdi32.remove(dc).is_some()
}

/// 手続きに渡した DC か領域を gdi32 から消す。ゲストが手続きの中で消していれば何もしない (どちらでも無くなる)。
///
/// # 契約
/// - 後: 渡したものが無い @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn discard_lent(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    let (win, _) = ctx.whole();
    win.gdi32.remove(dc);
}

/// 手続きに渡す領域を gdi32 に作る。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きれば `Limit(Objects)`
/// - 後: 画面の座標の領域 `region` の新しいハンドル (戻れば [`discard_lent`] が消す) @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 資源の表を書き換えられる形で借りる。どの資源も変えない
pub(super) fn lent_region(ctx: &mut Ctx<'_, '_, User>, region: Region) -> Result<Hgdi, End> {
    let (win, _) = ctx.whole();
    win.gdi32.insert(crate::win::gdi32::Object::Region(region)).ok_or(End::Limit(kome::Resource::Objects))
}

/// ウィンドウの DC の描ける範囲を `system` にする。
///
/// # 契約
/// - 拒む: そういう DC が無ければ内部の不変条件の違反
/// - 後: DC の描ける範囲が `system` @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
pub(super) fn set_dc_system(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, system: Region) -> Result<(), End> {
    let (win, _) = ctx.whole();
    win.gdi32.dc_state_mut(dc).ok_or(crate::win::state("ウィンドウの DC が無い"))?.system = Some(system);
    Ok(())
}

/// 大域のアトムの表 (kernel32) に名前を足す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 名前のアトム (あれば参照を一つ増やす)。番号か参照の数が尽きれば `None` @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &[u8]) -> Option<u16>)]
pub(super) fn add_atom(ctx: &mut Ctx<'_, '_, User>, name: &[u8]) -> Option<u16> {
    let (win, _) = ctx.whole();
    win.kernel32.atoms.add(name)
}

/// 大域のアトムの表 (kernel32) で名前を探す。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 名前のアトム @test(the_atoms_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, &[u8]) -> Option<u16>)]
pub(super) fn find_atom(ctx: &Ctx<'_, '_, User>, name: &[u8]) -> Option<u16> {
    ctx.view().kernel32.atoms.find(name)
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
    win.kernel32.atoms.delete(atom);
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
    super::atoms::release_props(&mut win.kernel32.atoms, props);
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
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, i32, i32) -> Result<(), End>)]
pub(super) fn erase_background(ctx: &mut Ctx<'_, '_, User>, dc: u32, brush: u32, width: i32, height: i32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let brush = super::syscolor::numbered(brush).map_or(brush, |(index, color)| win.gdi32.system_brush(index, color).0);
    crate::win::gdi32::erase_background(&mut Ctx::new(win, env, at), dc, brush, width, height)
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
    let spec = crate::win::api::find(dll, name).ok_or(crate::win::state("表に無いシステムのクラスの手続き"))?;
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
#[flux_rs::spec(fn(&Ctx<User>) -> bool)]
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
#[flux_rs::spec(fn(&Ctx<User>, &str) -> bool)]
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
    win.gdi32.dialog_font(height, weight, face, code_page).ok_or(End::Limit(kome::Resource::Objects))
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
    win.gdi32.base_units(font)
}

/// フォント `font` を選んだ Edit の、文字の左の余白 ([`crate::win::gdi32::Gdi::edit_margin`])。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::Gdi::edit_margin`] の拒むもの
/// - 後: [`crate::win::gdi32::Gdi::edit_margin`] と同じ @test(sake::guests dxmenuja::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi) -> Result<i32, crate::win::gdi32::text::font::BaseUnitsError>)]
pub(super) fn edit_margin(ctx: &Ctx<'_, '_, User>, font: Hgdi) -> Result<i32, crate::win::gdi32::text::font::BaseUnitsError> {
    ctx.view().gdi32.edit_margin(font)
}

/// フォント `font` (0 なら DC を作ったときのフォント) の LOGFONTA ([`crate::win::gdi32::Gdi::logfont_of`])。
///
/// # 契約
/// - 拒む: 生きたフォントでなければ `None`
/// - 後: [`crate::win::gdi32::Gdi::logfont_of`] と同じ @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi) -> Option<[u8; 60]>)]
pub(super) fn logfont(ctx: &Ctx<'_, '_, User>, font: Hgdi) -> Option<[u8; 60]> {
    ctx.view().gdi32.logfont_of(font)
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
    win.gdi32.keep_deleted(font);
}

/// ウィンドウ `hwnd` の IME の入力文脈を imm32 の ImmAssociateContext で外したか。
///
/// # 契約
/// - 後: 外して付け直していなければ真 @test(sake::guests showpopcap::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> bool)]
pub(super) fn ime_detached(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> bool {
    ctx.view().imm32.detached(hwnd)
}

/// 流れ `stream` (CreateStreamOnHGlobal) の中身の場所と大きさ。sake の流れは読み書きも位置の移動も持たないので、位置はいつも先頭。
///
/// # 契約
/// - 拒む: CreateStreamOnHGlobal の流れでなければ `None`。中身の無いブロックは `End`
/// - 後: 流れのブロックの中身の場所と頼まれた大きさ @test(sake::webpage the_page_follows_its_window)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を引くために書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Option<(u32, u32)>, End>)]
pub(super) fn stream_contents(ctx: &mut Ctx<'_, '_, User>, api: &'static str, stream: u32) -> Result<Option<(u32, u32)>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let Some(memory) = crate::win::ole32::stream::hglobal(&win.ole32, stream) else { return Ok(None) };
    crate::win::kernel32::global::block_contents(&Ctx::new(win, env, at), api, memory).map(Some)
}

/// ウィンドウ `hwnd` へ描く、フォント `font` (0 なら作ったときのフォント) を選んだ DC を gdi32 に作る。描ける範囲は `system`。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`
/// - 後: 新しいウィンドウの DC @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
///
/// 篩型で絞らない: フォントのハンドルはどの値でも (選ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Region, u32) -> Result<Hgdi, End>)]
pub(super) fn control_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, system: Region, font: u32) -> Result<Hgdi, End> {
    let dc = window_dc(ctx, hwnd, system)?;
    let (win, _) = ctx.whole();
    if font != 0 {
        win.gdi32.dc_state_mut(dc).ok_or(crate::win::state("ウィンドウの DC が無い"))?.font = Hgdi(font);
    }
    Ok(dc)
}

/// WM_CTLCOLOR* の既定の処理: DC `dc` の文字と背景の色を替え、背景のシステムの色の消えないブラシを返す。
///
/// # 契約
/// - 拒む: DC でなければ `None`
/// - 後: 文字の色が `text`、背景の色が `back` で、`back` のブラシのハンドル @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, super::syscolor::Color, super::syscolor::Color) -> Option<u32>)]
pub(super) fn color_dc(ctx: &mut Ctx<'_, '_, User>, dc: u32, text: super::syscolor::Color, back: super::syscolor::Color) -> Option<u32> {
    use super::syscolor::rgb;
    let (win, _) = ctx.whole();
    let state = win.gdi32.dc_state_mut(Hgdi(dc))?;
    state.attributes.text = rgb(text).colorref();
    state.attributes.background = rgb(back).colorref();
    Some(win.gdi32.system_brush(back.index(), rgb(back)).0)
}

/// DC `dc` の色と、WM_CTLCOLOR* の答えのブラシ `brush` が、既定の処理 ([`color_dc`]) の置くもののままか。
///
/// # 契約
/// - 拒む: DC が無ければ偽
/// - 後: 文字の色が `text`、背景の色が `back`、`brush` がその背景の色の消えないブラシなら真 @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, Hgdi, super::syscolor::Color, super::syscolor::Color) -> bool)]
pub(super) fn default_colors(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, brush: Hgdi, text: super::syscolor::Color, back: super::syscolor::Color) -> bool {
    use super::syscolor::rgb;
    let (win, _) = ctx.whole();
    let expected = win.gdi32.system_brush(back.index(), rgb(back));
    win.gdi32.dc_state_mut(dc).is_some_and(|state| state.attributes.text == rgb(text).colorref() && state.attributes.background == rgb(back).colorref()) && brush == expected
}

/// DC `dc` の選んだフォントでの、文字列の寸法 ([`crate::win::gdi32::look::text_size`])。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::look::text_size`] の拒むもの
/// - 後: その答え @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi, &[u8]) -> Result<crate::win::gdi32::look::TextSize, End>)]
pub(super) fn text_size(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8]) -> Result<crate::win::gdi32::look::TextSize, End> {
    crate::win::gdi32::look::text_size(&ctx.view().gdi32, dc.0, text)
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
#[flux_rs::spec(fn(&[u8], &[u8], crate::run::CodePage) -> Option<core::cmp::Ordering>)]
pub(super) fn text_order(first: &[u8], second: &[u8], code_page: crate::run::CodePage) -> Option<core::cmp::Ordering> {
    crate::win::kernel32::sortkey::text_order(first, second, code_page)
}
