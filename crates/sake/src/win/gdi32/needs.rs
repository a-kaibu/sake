//! gdi32 が他の DLL とプロセス全体に頼むこと。gdi32 の処理の関数が自分の状態 ([`super::Gdi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use core::ops::Range;

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::host::HostPath;
use crate::run::Screen;
use crate::win::api::unsupported;
use crate::win::cases::Opengl32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::global;
use crate::win::kernel32::folders::{Chars, Named};
use crate::win::kernel32::vm::Origin;
use crate::win::opengl32::Opengl32;
use crate::win::opengl32::formats::{Aim, Answer};
use crate::win::opengl32::paint::flip;
use crate::win::opengl32::seen::MAIN_PLANE;
use crate::win::state;
use crate::win::user32::Hwnd;

use super::Gdi;
use super::surface::{Area, Layout};

/// DIB の画素を置く `len` バイトの領域をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した 0 の領域の先頭 @test(sake::guests gdibits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, PageLen) -> Result<Va, End>)]
pub(super) fn allocate_dib_bits(ctx: &mut Ctx<'_, '_, Gdi>, len: PageLen) -> Result<Va, End> {
    let (win, env) = ctx.whole();
    win.allocate(env, len, Origin::DibBits)?.map_err(End::Limit)
}

/// [`allocate_dib_bits`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`allocate_dib_bits`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake::guests gdibits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
pub(super) fn release_dib_bits(ctx: &mut Ctx<'_, '_, Gdi>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// DC のウィンドウ `hwnd` の、今描ける面の並び (user32 のウィンドウの表)。
///
/// 見えないウィンドウ、クライアントの大きさが 0 のウィンドウ、壊した後も残るクラスの DC の指すウィンドウは、描けるところの無い
/// [`Layout::EMPTY`] (Windows 実機 guest/classdc.golden: 隠れたウィンドウの DC の GetClipBox は NULLREGION と空の矩形)。
/// 様式の書き換えで隠した直後だけは、前に得た DC でまだ描ける (guest/restyle.golden)。
///
/// # 契約
/// - 拒む: 残るクラスの DC の他に、壊したウィンドウを指す DC なら `End` (内部の不変条件の違反)
/// - 後: 見えるウィンドウと、様式の書き換えで隠して DC の範囲を作り直していないウィンドウの、クライアントの面の並び。上の場合は空の並び @test(sake::gui gui::the_gui_scenario_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn window_layout(ctx: &Ctx<'_, '_, Gdi>, hwnd: Hwnd) -> Result<Layout, End> {
    let user = &ctx.view().user32;
    let Some(window) = user.window(hwnd.0) else {
        return if user.dcs.aims_at(hwnd) { Ok(Layout::EMPTY) } else { Err(state("DC のウィンドウが無い")) };
    };
    Ok(if user.style_hidden.drawable(hwnd) || crate::win::user32::family::shown(user, hwnd) { window.layout().unwrap_or(Layout::EMPTY) } else { Layout::EMPTY })
}

/// DC のウィンドウ `hwnd` の、今描ける範囲 (クライアントの座標): 面 ([`window_layout`]) のうち画面に入る所。ウィンドウの DC は画面から
/// はみ出さない (Windows 実機 guest/fulldraw.golden の dc)。
///
/// # 契約
/// - 拒む: [`window_layout`] の拒むウィンドウなら `End` (内部の不変条件の違反)
/// - 後: 面の全体と画面の重なり @test(sake::guests fulldraw::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn window_area(ctx: &Ctx<'_, '_, Gdi>, hwnd: Hwnd) -> Result<Area, End> {
    let bounds = window_layout(ctx, hwnd)?.bounds();
    Ok(ctx.view().user32.screen_area(hwnd).map_or(bounds, |screen| bounds.intersect(screen)))
}

/// DC のウィンドウ `hwnd` のクライアントの左上の画面の座標 (user32 のウィンドウの表)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End` (内部の不変条件の違反)
/// - 後: クライアントの左上の (x, y) @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 座標はどの値でも (画面の外のウィンドウもある)
#[flux_rs::spec(fn(&Ctx<Gdi>, Hwnd) -> Result<(i32, i32), End>)]
pub(super) fn client_origin(ctx: &Ctx<'_, '_, Gdi>, hwnd: Hwnd) -> Result<(i32, i32), End> {
    let window = ctx.view().user32.window(hwnd.0).ok_or(state("DC のウィンドウが無い"))?;
    Ok((window.client.left, window.client.top))
}

/// 動かせるメモリ `handle` を kernel32 の GlobalLock で固定する。
///
/// # 契約
/// - 拒む: GlobalLock の拒む手なら `End`
/// - 後: 中身の場所 (捨てたブロックは 0) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — GlobalLock に従う
///
/// 篩型で絞らない: ハンドルはどの値でも (kernel32 が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<u32, End>)]
pub(super) fn lock_global(ctx: &mut Ctx<'_, '_, Gdi>, handle: u32) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::locked(&mut Ctx::new(win, env, at), handle)
}

/// 動かせるメモリ `handle` を kernel32 の GlobalUnlock で放す。
///
/// # 契約
/// - 拒む: GlobalUnlock の拒む手なら `End`
/// - 後: 鍵を一つ外し、最後のエラーは GlobalUnlock のとおり @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — GlobalUnlock に従う
///
/// 篩型で絞らない: ハンドルはどの値でも (kernel32 が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<(), End>)]
pub(super) fn unlock_global(ctx: &mut Ctx<'_, '_, Gdi>, handle: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::unlocked(&mut Ctx::new(win, env, at), handle)
}

/// ウィンドウ `hwnd` の面の `range` のバイト。まだ描いていない面は 0。子のウィンドウの面は一番上の親の面の一部。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End` (内部の不変条件の違反)
/// - 後: 面の範囲のバイトの写し (面の外は 0)。子はいちばん上の親の面の中の写し @test(sake::gui gui::the_gui_scenario_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 溜めた描く命令を塗るために書き換えられる形で借りる。見える画素は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Hwnd, Range<usize>) -> Result<Vec<u8>, End>)]
pub(super) fn read_window(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, range: Range<usize>) -> Result<Vec<u8>, End> {
    let (win, _) = ctx.whole();
    win.user32.pixels_in(hwnd, range).ok_or(state("DC のウィンドウが無い"))
}

/// ウィンドウ `hwnd` の面をクライアントの大きさにして、`draw` で書き、書けたら描いた印を付ける。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、`draw` が拒めば `End`
/// - 後: `draw` が書いた面に描いた印を付けた。子はいちばん上の親の面の中の写しに書いて戻す @test(sake::gui gui::the_gui_scenario_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を伸ばした後か、`draw` が書く途中で止まる
/// - 順序: 面を伸ばしてから書き、描いた印を付ける
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, Hwnd, F) -> Result<(), End>)]
pub(super) fn draw_window<F: FnOnce(&mut Vec<u8>) -> Result<(), End>>(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, draw: F) -> Result<(), End> {
    let (win, _) = ctx.whole();
    win.user32.draw(hwnd, draw).ok_or(state("DC のウィンドウが無い"))?
}

/// ウィンドウ `hwnd` のクライアントの行ごとに、面の画素を `draw` に直に書かせ、描いた印を付ける (子の写しを作って戻さない)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End` (内部の不変条件の違反)
/// - 後: 面の中に見えるクライアントの行ごとに、行・初めの列・画素の並びで `draw` を呼び、描いた印を付けた @test(sake::guests gdistretch::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ウィンドウの表を借りるだけで、面は変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, Hwnd, F) -> Result<(), End>)]
pub(super) fn cover_window<F: FnMut(usize, usize, &mut [u8])>(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, draw: F) -> Result<(), End> {
    let (win, _) = ctx.whole();
    win.user32.cover(hwnd, draw).ok_or(state("DC のウィンドウが無い"))
}

/// ファイルのフォントの関数 `api` の名前の引数 `name` (`chars` の文字) を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前、ゲストへ誤りを返す名前 (Windows で測っていない) なら `End`
/// - 後: 道筋。読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests fontfile::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, Chars) -> Result<Result<HostPath, crate::win::Reply>, End>)]
pub(super) fn font_path(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, name: u32, chars: Chars) -> Result<Result<HostPath, crate::win::Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    match crate::win::kernel32::folders::read_path_in(&mut Ctx::new(win, env, at), api, name, chars)? {
        Named::Path(path) => Ok(Ok(path)),
        Named::Raise(reply) => Ok(Err(reply)),
        Named::Fail(_) => Err(crate::win::api::unsupported(api, crate::win::cases::Gdi32Case::UnmeasuredFontFileName)),
    }
}

/// 今の画面の大きさ (user32 のデスクトップ)。
///
/// # 契約
/// - 後: 実行の設定か ChangeDisplaySettingsA で替わった画面 @test(sake::guests screenhd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態の値を返すだけ
#[flux_rs::spec(fn(&Ctx<Gdi>) -> Screen)]
pub(super) const fn screen(ctx: &Ctx<'_, '_, Gdi>) -> Screen {
    ctx.view().user32.desktop.screen
}

/// 画素の形式の関数の中身を、opengl32 の状態と、ハンドル `dc` が指すものを渡して呼ぶ。
///
/// opengl32 が載っていなければ、Windows の gdi32 は呼び出しの間だけ読み込んで放すので、`call` は初めの状態を使い、変えた
/// 状態は残らない (guest/pixfmt.golden)。
///
/// # 契約
/// - 後: `call` の値。opengl32 が載っていれば `call` の変えた状態が残る @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn with_pixel_formats<T>(ctx: &mut Ctx<'_, '_, Gdi>, dc: super::Hgdi, call: impl FnOnce(&mut Opengl32, Aim) -> T) -> T {
    let (win, _) = ctx.whole();
    let aim = crate::win::opengl32::needs::aim_of(win, dc);
    if win.table_loaded("opengl32") { call(&mut win.opengl32, aim) } else { call(&mut Opengl32::default(), aim) }
}

/// DC `dc` の表と裏の面を入れ替える (opengl32)。
///
/// # 契約
/// - 拒む: 消した DC、ウィンドウの画素を書けなければ `End`
/// - 後: [`crate::win::opengl32::seen::Seen::swap`] の答え。裏の面があればウィンドウに写す。opengl32 が載っていなければ、形式を選んでいないときの答え @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<Answer, End>)]
pub(super) fn swap_buffers(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32) -> Result<Answer, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    if !win.table_loaded("opengl32") {
        return with_pixel_formats(ctx, super::Hgdi(dc), |formats, aim| formats.seen(aim).swap()).ok_or(unsupported("SwapBuffers", Opengl32Case::EndedDc));
    }
    flip(&mut Ctx::new(win, env, at), "SwapBuffers", (dc, MAIN_PLANE), |seen, _| seen.swap())
}

/// SetPixelFormat を呼んだことを覚える。
///
/// # 契約
/// - 後: プロセスの終わりまで [`pixel_format_asked`] が真 (opengl32 を放しても残る) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) const fn ask_pixel_format(ctx: &mut Ctx<'_, '_, Gdi>) {
    let (win, _) = ctx.whole();
    win.opengl32.asked = true;
}

/// プロセスで SetPixelFormat を一度でも呼んだか (それまでの GetPixelFormat は、失敗しても最後のエラーを変えない)。
///
/// # 契約
/// - 後: [`ask_pixel_format`] の後なら真 @test(sake::guests pixopen::the_default_host_matches_windows)
pub(super) const fn pixel_format_asked(ctx: &Ctx<'_, '_, Gdi>) -> bool {
    ctx.view().opengl32.asked
}
