//! gdi32 が他の DLL とプロセス全体に頼むこと。gdi32 の処理の関数が自分の状態 ([`super::Gdi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use core::ops::Range;

use crate::end::End;
use crate::guest::Va;
use crate::host::HostPath;
use crate::win::ctx::Ctx;
use crate::win::kernel32::file::{Started, Unstarted};
use crate::win::kernel32::folders::{Chars, Named};
use crate::win::kernel32::vm::Origin;
use crate::win::state;
use crate::win::user32::Hwnd;

use super::Gdi;
use super::surface::Layout;

/// DIB の画素を置く `len` バイトの領域をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した 0 の領域の先頭 @test(sake::guests gdibits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<Va, End>)]
pub(super) fn allocate_dib_bits(ctx: &mut Ctx<'_, '_, Gdi>, len: u32) -> Result<Va, End> {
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

/// DC のウィンドウ `hwnd` の面の並び (user32 のウィンドウの表)。
///
/// # 契約
/// - 拒む: ウィンドウが無いか面の大きさが無ければ `End` (内部の不変条件の違反)
/// - 後: ウィンドウのクライアントの面の並び @test(sake::gui gui::the_gui_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn window_layout(ctx: &Ctx<'_, '_, Gdi>, hwnd: Hwnd) -> Result<Layout, End> {
    ctx.view().user32.window(hwnd.0).ok_or(state("DC のウィンドウが無い"))?.layout().ok_or(state("ウィンドウの面の大きさ"))
}

/// ウィンドウ `hwnd` の面の `range` のバイト。まだ描いていない面は 0。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End` (内部の不変条件の違反)
/// - 後: 面の範囲のバイトの写し (面の外は 0)。子はいちばん上の親の面の中の写し @test(sake::gui gui::the_gui_scenario_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, Hwnd, Range<usize>) -> Result<Vec<u8>, End>)]
pub(super) fn read_window(ctx: &Ctx<'_, '_, Gdi>, hwnd: Hwnd, range: Range<usize>) -> Result<Vec<u8>, End> {
    let user = &ctx.view().user32;
    let window = user.window(hwnd.0).ok_or(state("DC のウィンドウが無い"))?;
    if let Some(shared) = user.shared(hwnd) {
        let root = user.window(shared.root.0).ok_or(state("子の親の面が無い"))?;
        return Ok(shared.lift(&root.surface).get(range.clone()).map_or_else(|| vec![0; range.len()], <[u8]>::to_vec));
    }
    Ok(window.surface.get(range.clone()).map_or_else(|| vec![0; range.len()], <[u8]>::to_vec))
}

/// ウィンドウ `hwnd` の面を並び `layout` の大きさにして、`draw` で書き、書けたら描いた印を付ける。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、`draw` が拒めば `End`
/// - 後: `draw` が書いた面に描いた印を付けた。子はいちばん上の親の面の中の写しに書いて戻す @test(sake::gui gui::the_gui_scenario_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を伸ばした後か、`draw` が書く途中で止まる
/// - 順序: 面を伸ばしてから書き、描いた印を付ける
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, Hwnd, Layout, F) -> Result<(), End>)]
pub(super) fn draw_window<F: FnOnce(&mut Vec<u8>) -> Result<(), End>>(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, layout: Layout, draw: F) -> Result<(), End> {
    let (win, _) = ctx.whole();
    if let Some(shared) = win.user32.shared(hwnd) {
        let root = win.user32.windows.get_mut(&shared.root).ok_or(state("子の親の面が無い"))?;
        let mut pixels = shared.lift(&root.surface);
        draw(&mut pixels)?;
        shared.lower(&mut root.surface, &pixels);
        root.drawn = true;
        return Ok(());
    }
    let window = win.user32.windows.get_mut(&hwnd).ok_or(state("DC のウィンドウが無い"))?;
    window.surface.resize(crate::guest::host_len(layout.bytes()), 0);
    draw(&mut window.surface)?;
    window.drawn = true;
    Ok(())
}

/// ウィンドウ `hwnd` の面を `draw` で書き換え、書けた (真を返した) ときだけ描いた印を付ける。
///
/// # 契約
/// - 後: ウィンドウがあり `draw` が真なら描いた印を付けて真、それ以外は偽。子はいちばん上の親の面の中の写しに書いて戻す @test(sake::guests gdistretch::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, Hwnd, F) -> bool)]
pub(super) fn try_draw_window<F: FnOnce(&mut Vec<u8>) -> bool>(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, draw: F) -> bool {
    let (win, _) = ctx.whole();
    if let Some(shared) = win.user32.shared(hwnd) {
        let Some(root) = win.user32.windows.get_mut(&shared.root) else { return false };
        let mut pixels = shared.lift(&root.surface);
        if !draw(&mut pixels) {
            return false;
        }
        shared.lower(&mut root.surface, &pixels);
        root.drawn = true;
        return true;
    }
    let Some(window) = win.user32.windows.get_mut(&hwnd) else { return false };
    if !draw(&mut window.surface) {
        return false;
    }
    window.drawn = true;
    true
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

/// 道筋 `path` のフォントのファイル全体の読み込みを始める (kernel32 の [`read_whole`](crate::win::kernel32::file::read_whole))。
///
/// # 契約
/// - 拒む: kernel32 の `read_whole` の拒むものなら `End`
/// - 後: kernel32 の `read_whole` の答え @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる
///
/// 篩型で絞らない: 道筋はどの値でも (記憶域へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &HostPath) -> Result<Result<Started, Unstarted>, End>)]
pub(super) fn read_font_file(ctx: &mut Ctx<'_, '_, Gdi>, path: &HostPath) -> Result<Result<Started, Unstarted>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::file::read_whole(&mut Ctx::new(win, env, at), path)
}

/// 全体を読んだフォントのファイルの要求の終端 `outcome` と中身 `data` から読んだバイト (kernel32 の
/// [`whole_bytes`](crate::win::kernel32::file::whole_bytes))。
///
/// # 契約
/// - 拒む: kernel32 の `whole_bytes` の拒むものなら `End`
/// - 後: kernel32 の `whole_bytes` の答え (`expected` はファイルの表の長さ) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (切り出すだけ)
#[flux_rs::spec(fn(kome::IoOutcome, u64, &[u8]) -> Result<Option<&[u8]>, End>)]
pub(super) fn whole_font_bytes(outcome: kome::IoOutcome, expected: u64, data: &[u8]) -> Result<Option<&[u8]>, End> {
    crate::win::kernel32::file::whole_bytes(outcome, expected, data)
}
