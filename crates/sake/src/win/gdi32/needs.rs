//! gdi32 が他の DLL とプロセス全体に頼むこと。gdi32 の処理の関数が自分の状態 ([`super::Gdi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use core::ops::Range;

use crate::end::End;
use crate::guest::{PageLen, Va};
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

/// ウィンドウ `hwnd` の面の `range` のバイト。まだ描いていない面は 0。子のウィンドウの面は一番上の親の面の一部
/// ([`Place`])。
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
    let user = &ctx.view().user32;
    let place = Place::of(user, hwnd)?;
    let surface = &user.window(place.root.0).ok_or(state("DC のウィンドウが無い"))?.surface;
    if place.root == hwnd {
        return Ok(surface.get(range.clone()).map_or_else(|| vec![0; range.len()], <[u8]>::to_vec));
    }
    let mut bytes = vec![0; range.len()];
    for piece in place.pieces(range) {
        if let (Some(to), Some(from)) = (bytes.get_mut(piece.own), surface.get(piece.root)) {
            to.copy_from_slice(from);
        }
    }
    Ok(bytes)
}

/// ウィンドウ `hwnd` の面の `range` へ `bytes` を書き、面を持つウィンドウに描いた印を付ける。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、`range` が面の外なら `End`
/// - 後: 面の `range` が `bytes` で、面に描いた印を付けた。子のウィンドウなら一番上の親の面の、子の置かれた所 (親の面の外は捨てる) @test(sake::gui gui::the_gui_scenario_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を伸ばした後で止まる
/// - 順序: 面を伸ばしてから書き、描いた印を付ける
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Hwnd, Range<usize>, &[u8]) -> Result<(), End>)]
pub(super) fn write_window(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, range: Range<usize>, bytes: &[u8]) -> Result<(), End> {
    let (win, _) = ctx.whole();
    let place = Place::of(&win.user32, hwnd)?;
    let window = win.user32.windows.get_mut(&place.root).ok_or(state("DC のウィンドウが無い"))?;
    window.surface.resize(place.len, 0);
    if place.root == hwnd {
        window.surface.get_mut(range).ok_or(state("面の外の帯"))?.copy_from_slice(bytes);
    } else {
        for piece in place.pieces(range) {
            if let (Some(to), Some(from)) = (window.surface.get_mut(piece.root), bytes.get(piece.own)) {
                to.copy_from_slice(from);
            }
        }
    }
    window.drawn = true;
    Ok(())
}

/// 親の無いウィンドウ `hwnd` の面を `draw` で書き換え、書けた (真を返した) ときだけ描いた印を付ける。
///
/// # 契約
/// - 後: 親の無いウィンドウで `draw` が真なら描いた印を付けて真、それ以外は偽 @test(sake::guests gdistretch::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, Hwnd, F) -> bool)]
pub(super) fn try_draw_window<F: FnOnce(&mut Vec<u8>) -> bool>(ctx: &mut Ctx<'_, '_, Gdi>, hwnd: Hwnd, draw: F) -> bool {
    let (win, _) = ctx.whole();
    if !Place::of(&win.user32, hwnd).is_ok_and(|place| place.root == hwnd) {
        return false;
    }
    let Some(window) = win.user32.windows.get_mut(&hwnd) else { return false };
    if !draw(&mut window.surface) {
        return false;
    }
    window.drawn = true;
    true
}

/// ウィンドウの面の置き場所: 子のウィンドウは自分の面を持たず、一番上の親のクライアントの面の一部を面とする
/// (Windows の画面と同じく、親の DC から子の画素が読める。guest/dxmenu.golden の pixels)。
struct Place {
    /// 面を持つウィンドウ (一番上の親)。
    root: Hwnd,
    /// 親の面のバイト数。
    len: usize,
    /// 親の面の一行のバイト数。
    root_stride: usize,
    /// 子の面の一行のバイト数。
    stride: usize,
    /// 子の左上の、親の面での列 (バイト) と行。
    at: (i64, i64),
}

/// 子の面の一行の中の続きと、それの親の面での場所。
struct Piece {
    /// 親の面のバイトの範囲。
    root: Range<usize>,
    /// 求めた範囲の先頭から数えたバイトの範囲。
    own: Range<usize>,
}

impl Place {
    /// ウィンドウ `hwnd` の面の置き場所。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか親が無いか、クライアントの大きさが無ければ `End` (内部の不変条件の違反)
    /// - 後: 一番上の親と、その面の中の子の左上 @test(sake::guests dxmenu::the_default_host_matches_windows)
    fn of(user: &crate::win::user32::User, hwnd: Hwnd) -> Result<Place, End> {
        let window = user.window(hwnd.0).ok_or(state("DC のウィンドウが無い"))?;
        let root = user.root_of(hwnd);
        let top = user.window(root.0).ok_or(state("子の親が無い"))?;
        let layout = window.layout().ok_or(state("ウィンドウの面の大きさ"))?;
        let below = top.layout().ok_or(state("ウィンドウの面の大きさ"))?;
        let column = i64::from(window.client.left).saturating_sub(i64::from(top.client.left)).saturating_mul(4);
        let row = i64::from(window.client.top).saturating_sub(i64::from(top.client.top));
        Ok(Place { root, len: crate::guest::host_len(below.bytes()), root_stride: crate::guest::host_len(below.stride()), stride: crate::guest::host_len(layout.stride()), at: (column, row) })
    }

    /// 子の面のバイトの範囲 `range` を行ごとに分け、親の面の中にある所だけを、その場所と組にする。
    ///
    /// # 契約
    /// - 後: 範囲の行の順の、親の面の行の中の続き。親の面の外は含まない @test(sake::guests dxmenu::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (溢れは飽和し、親の面の外として捨てる)
    #[flux_rs::spec(fn(&Self, Range<usize>) -> Vec<Piece>)]
    fn pieces(&self, range: Range<usize>) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut from = range.start;
        while from < range.end {
            let row = from.checked_div(self.stride).unwrap_or(0);
            let start = row.saturating_mul(self.stride);
            let to = start.saturating_add(self.stride).min(range.end).max(from.saturating_add(1));
            if let Some(piece) = self.piece(row, from.saturating_sub(start)..to.saturating_sub(start), from.saturating_sub(range.start)) {
                pieces.push(piece);
            }
            from = to;
        }
        pieces
    }

    /// 子の行 `row` の列 `columns` (バイト) の、親の面の中の続き。`own` は求めた範囲の先頭からの `columns` の始まりの位置。
    ///
    /// # 契約
    /// - 拒む: 親の面の行の外だけなら `None`
    /// - 後: 親の面の行に収まる所の場所の組 @test(sake::guests dxmenu::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (収まらなければ断る)
    #[flux_rs::spec(fn(&Self, usize, Range<usize>, usize) -> Option<Piece>)]
    fn piece(&self, row: usize, columns: Range<usize>, own: usize) -> Option<Piece> {
        let signed = |value: usize| i64::try_from(value).ok();
        let line = usize::try_from(signed(row)?.checked_add(self.at.1)?).ok()?.checked_mul(self.root_stride)?;
        let left = signed(columns.start)?.checked_add(self.at.0)?;
        let start = left.max(0);
        let end = signed(columns.end)?.checked_add(self.at.0)?.min(signed(self.root_stride)?);
        if start >= end || line >= self.len {
            return None;
        }
        let cut = usize::try_from(start.checked_sub(left)?).ok()?;
        let (start, end) = (usize::try_from(start).ok()?, usize::try_from(end).ok()?);
        let first = own.checked_add(cut)?;
        Some(Piece { root: line.checked_add(start)?..line.checked_add(end)?, own: first..first.checked_add(end.checked_sub(start)?)? })
    }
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
