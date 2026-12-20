//! gdi32 が他の DLL とプロセス全体に頼むこと。gdi32 の処理の関数が自分の状態 ([`super::Gdi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use core::ops::Range;

use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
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
/// - 後: 面の範囲のバイトの写し (面の外は 0) @test(sake::gui gui::the_gui_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, Hwnd, Range<usize>) -> Result<Vec<u8>, End>)]
pub(super) fn read_window(ctx: &Ctx<'_, '_, Gdi>, hwnd: Hwnd, range: Range<usize>) -> Result<Vec<u8>, End> {
    let window = ctx.view().user32.window(hwnd.0).ok_or(state("DC のウィンドウが無い"))?;
    Ok(window.surface.get(range.clone()).map_or_else(|| vec![0; range.len()], <[u8]>::to_vec))
}

/// ウィンドウ `hwnd` の面を並び `layout` の大きさにして、`draw` で書き、書けたら描いた印を付ける。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、`draw` が拒めば `End`
/// - 後: `draw` が書いた面に描いた印を付けた @test(sake::gui gui::the_gui_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を伸ばした後か、`draw` が書く途中で止まる
/// - 順序: 面を伸ばしてから書き、描いた印を付ける
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, Hwnd, Layout, F) -> Result<(), End>)]
pub(super) fn draw_window<F: FnOnce(&mut Vec<u8>) -> Result<(), End>>(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, layout: Layout, draw: F) -> Result<(), End> {
    let (win, _) = ctx.whole();
    let window = win.user32.windows.get_mut(&hwnd).ok_or(state("DC のウィンドウが無い"))?;
    window.surface.resize(crate::guest::host_len(layout.bytes()), 0);
    draw(&mut window.surface)?;
    window.drawn = true;
    Ok(())
}

/// ウィンドウ `hwnd` の面を `draw` で書き換え、書けた (真を返した) ときだけ描いた印を付ける。
///
/// # 契約
/// - 後: ウィンドウがあり `draw` が真なら描いた印を付けて真、それ以外は偽 @test(sake::guests gdistretch::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, Hwnd, F) -> bool)]
pub(super) fn try_draw_window<F: FnOnce(&mut Vec<u8>) -> bool>(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, draw: F) -> bool {
    let (win, _) = ctx.whole();
    let Some(window) = win.user32.windows.get_mut(&hwnd) else { return false };
    if !draw(&mut window.surface) {
        return false;
    }
    window.drawn = true;
    true
}

/// ファイルのフォントの名前の指す先 ([`font_file`] の答え)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FontFile {
    /// 名前の先にファイルもディレクトリも無い (道筋の途中が無いときも)。
    Missing,
    /// 名前の先にファイルかディレクトリがある。
    Present,
}

/// ANSI のファイルの名前 `name` の先があるか (kernel32 の今のディレクトリから解き、開いてすぐ閉じる)。
///
/// # 契約
/// - 拒む: `read_name` の拒む名前、[`resolve`](crate::win::kernel32::path::resolve) の拒む名前とゲストへ誤りを返す名前 (Windows で測っていない)、無い・ある以外の記憶域の失敗なら `End`
/// - 後: 名前の先が無ければ `Missing`、ファイルかディレクトリなら `Present` (開いたファイルは閉じる)。読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests fontfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<Result<FontFile, crate::win::Reply>, End>)]
pub(super) fn font_file(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, name: u32) -> Result<Result<FontFile, crate::win::Reply>, End> {
    use crate::host::{Create, OpenHow, StorageError};
    use crate::win::kernel32::path::{PathError, resolve};
    let at = ctx.at();
    let process = ctx.core().process;
    let code_page = ctx.core().code_page;
    let bytes = match crate::win::kernel32::folders::read_name(process, ctx.env(), at, api, name)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let (win, env) = ctx.whole();
    let path = match resolve(&bytes, code_page, &win.kernel32.current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(_)) => return Err(crate::win::api::unsupported(api, crate::win::cases::Gdi32Case::UnmeasuredFontFileName)),
        Err(PathError::Unsupported(case)) => return Err(crate::win::api::unsupported(api, case)),
    };
    match env.host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => {
            env.host.close(opened.file);
            Ok(Ok(FontFile::Present))
        }
        Err(StorageError::IsDirectory) => Ok(Ok(FontFile::Present)),
        Err(StorageError::NotFound | StorageError::PathNotFound) => Ok(Ok(FontFile::Missing)),
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
    }
}
