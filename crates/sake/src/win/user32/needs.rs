//! user32 が他の DLL とプロセス全体に頼むこと。user32 の処理の関数が自分の状態 ([`super::User`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::IoOutcome;

use crate::end::End;
use crate::host::HostPath;
use crate::win::kernel32::file::{Started, Unstarted, Writers};
use crate::win::kernel32::folders::{Chars, Named};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::Region;

use super::{Hwnd, User};

/// ウィンドウ `hwnd` の DC の描ける範囲: 子は `system` のうち見えている所 ([`User::child_area`])、他は `system` のまま。
///
/// # 契約
/// - 後: 子なら `system` と見えている所の重なり、他は `system` @test(sake::guests ctlpaint::the_default_host_matches_windows)
fn drawable(user: &User, hwnd: Hwnd, system: Region) -> Region {
    match user.child_area(hwnd) {
        Some(area) => system.intersect(area),
        None => system,
    }
}

/// ウィンドウ `hwnd` へ描く DC を gdi32 に作る。描ける範囲は `system` ([`drawable`] で子の見える所に狭める)。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`
/// - 後: 新しいウィンドウの DC @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
pub(super) fn window_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, system: Region) -> Result<Hgdi, End> {
    let system = drawable(ctx.dll(), hwnd, system);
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

/// 手続きに渡した DC を gdi32 から消す。ゲストが手続きの中で DC を消していれば何もしない (どちらでも DC は無くなる)。
///
/// # 契約
/// - 後: DC が無い @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn discard_dc(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    let (win, _) = ctx.whole();
    win.gdi32.remove(dc);
}

/// ウィンドウ `hwnd` の DC の描ける範囲を `system` にする ([`drawable`] で子の見える所に狭める)。
///
/// # 契約
/// - 拒む: そういう DC が無ければ内部の不変条件の違反
/// - 後: DC の描ける範囲が `system` @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる
pub(super) fn set_dc_system(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, system: Region) -> Result<(), End> {
    let system = drawable(ctx.dll(), hwnd, system);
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

/// gdi32 の DC `dc` でクライアント (`width` × `height`) をブラシ `brush` で塗る (WM_ERASEBKGND の既定の処理)。
///
/// # 契約
/// - 拒む: [`crate::win::gdi32::erase_background`] の拒むもの
/// - 後: [`crate::win::gdi32::erase_background`] と同じ @test(sake::guests showframed::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&mut Ctx<User>, i32, u32, &[u8]) -> Result<Hgdi, End>)]
pub(super) fn dialog_font(ctx: &mut Ctx<'_, '_, User>, height: i32, weight: u32, face: &[u8]) -> Result<Hgdi, End> {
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
    let code_page = ctx.core().code_page;
    let (win, _) = ctx.whole();
    win.gdi32.base_units(font, code_page)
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

/// DC に選んだフォントの文字の列の高さと平均の幅 ([`crate::win::gdi32::text::extent::cell`])。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの
/// - 後: tmHeight と tmAveCharWidth @test(sake::guests drawcalc_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<(i32, i32), End>)]
pub(super) fn text_cell(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32) -> Result<(i32, i32), End> {
    crate::win::gdi32::text::extent::cell(&ctx.view().gdi32, api, dc, ctx.core().code_page)
}

/// DC に選んだフォントの文字 `unit` の幅 ([`crate::win::gdi32::text::extent::letter`])。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの
/// - 後: 画素の数 @test(sake::guests drawcalc_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルと文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32, u16) -> Result<i32, End>)]
pub(super) fn text_letter(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32, unit: u16) -> Result<i32, End> {
    crate::win::gdi32::text::extent::letter(&ctx.view().gdi32, api, dc, ctx.core().code_page, unit)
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
#[flux_rs::spec(fn(IoOutcome, u64, &[u8]) -> Result<Option<&[u8]>, End>)]
pub(super) fn whole_cursor_bytes(outcome: IoOutcome, expected: u64, data: &[u8]) -> Result<Option<&[u8]>, End> {
    crate::win::kernel32::file::whole_bytes(outcome, expected, data)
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
    let color = crate::win::gdi32::surface::Rgb::from_colorref(super::syscolor::system_color(index)).unwrap_or(crate::win::gdi32::surface::Rgb { red: 0, green: 0, blue: 0 });
    let (win, _) = ctx.whole();
    win.gdi32.system_brush(index, color).0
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
    win.gdi32.control_font(dc, font);
}

/// DC `dc` の文字の色と背景の色 (COLORREF)。
///
/// # 契約
/// - 拒む: DC でなければ `None`
/// - 後: 文字の色と背景の色 @test(sake::guests ctlpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi) -> Option<(u32, u32)>)]
pub(super) fn dc_colors(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Option<(u32, u32)> {
    ctx.view().gdi32.control_colors(dc)
}

/// DC `dc` の文字の色と背景の色を替える (COLORREF)。DC でなければ何もしない。
///
/// # 契約
/// - 後: DC の文字の色が `text`、背景の色が `background` @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 色はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, u32, u32))]
pub(super) fn set_dc_colors(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, text: u32, background: u32) {
    let (win, _) = ctx.whole();
    win.gdi32.set_control_colors(dc, text, background);
}

/// DC `dc` の選んでいるフォントで組んだ一行 `units`。
///
/// # 契約
/// - 拒む: DC が無ければ内部の不変条件の違反。描けないフォントか字なら `End`
/// - 後: 幅と高さと字の像のある行 @test(sake::guests ctlpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (渡すだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, Hgdi, &[u16]) -> Result<crate::win::gdi32::text::system::StrikeLine, End>)]
pub(super) fn text_line(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: Hgdi, units: &[u16]) -> Result<crate::win::gdi32::text::system::StrikeLine, End> {
    let gdi = &ctx.view().gdi32;
    let font = gdi.dc_ref(dc).ok_or(crate::win::state("コントロールの DC が無い"))?.font;
    crate::win::gdi32::text::strike_draw::font_line(gdi, api, font, ctx.core().code_page, units)
}

/// DC `dc` の (0, 0) から、行ごとの色 `rows` の絵を置く。
///
/// # 契約
/// - 拒む: 描けない面なら `End`
/// - 後: DC の描ける範囲の (x, y) の画素が `rows` の y 行目の x 番目の色 @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 切り抜きの長方形の幾つかを塗った後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (面の外は切る)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hgdi, &[Vec<crate::win::gdi32::surface::Rgb>]) -> Result<(), End>)]
pub(super) fn plot(ctx: &mut Ctx<'_, '_, User>, api: &'static str, dc: Hgdi, rows: &[Vec<crate::win::gdi32::surface::Rgb>]) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::control::plot(&mut Ctx::new(win, env, at), api, dc, rows)
}

/// DC `dc` の `place` を左上に、行 `line` を色 `ink` で描く (背景は塗らない)。
///
/// # 契約
/// - 拒む: 描けない面なら `End`
/// - 後: 字の点が `ink` @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 切り抜きの長方形の幾つかを描いた後で止まる
///
/// 篩型で絞らない: 位置はどの値でも (面の外は切る)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hgdi, (i32, i32), &crate::win::gdi32::text::system::StrikeLine, crate::win::gdi32::surface::Rgb) -> Result<(), End>)]
pub(super) fn put_line(ctx: &mut Ctx<'_, '_, User>, api: &'static str, dc: Hgdi, place: (i32, i32), line: &crate::win::gdi32::text::system::StrikeLine, ink: crate::win::gdi32::surface::Rgb) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::text::strike_draw::put(&mut Ctx::new(win, env, at), api, dc.0, place, line, ink, None)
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
