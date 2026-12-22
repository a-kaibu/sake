//! カーソルの位置と囲いの API (SetCursorPos・GetCursorPos・GetCursorInfo・ClipCursor)。

use super::Point;
use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::win::abi::{self, Guest};
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::cursor::Hcursor;
use crate::win::{Env, Reply};

/// # 契約
/// - 拒む: アプリのウィンドウの上で位置の変わらない呼び出しなら `End`
/// - 後: 位置が同じで下にウィンドウが無ければ何もしない。他はカーソルを動かして WM_MOUSEMOVE を積み、TRUE を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — カーソルを動かす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_cursor_pos(ctx: &mut Ctx<'_, '_, User>, (x, y): (u32, u32)) -> Result<Reply, End> {
    let (user, _, env) = ctx.parts();
    place_cursor(user, env, "SetCursorPos", Point { x: x.cast_signed(), y: y.cast_signed() })?;
    Ok(Reply::Return(TRUE))
}

/// カーソルを `at` へ置く。`api` は止まるときの関数の名前。
///
/// # 契約
/// - 拒む: アプリのウィンドウの上で位置が変わらなければ `api` の `End`
/// - 後: 位置が同じで下にウィンドウが無ければ何もしない。他はカーソルを動かして WM_MOUSEMOVE を積む @test(the_input_scenario_matches_windows)
/// - 変える: user, env
/// - 失敗: 変えうる user, env — カーソルを動かす途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (画面の内へ収める)
#[flux_rs::spec(fn(&mut User, &mut Env, &str, Point) -> Result<(), End>)]
pub(in crate::win) fn place_cursor(user: &mut User, env: &mut Env<'_>, api: &'static str, at: Point) -> Result<(), End> {
    if user.desktop.cursor == at {
        // 下にこのアプリのウィンドウが無ければ、WM_MOUSEMOVE を作るかに関わらず何も届かない。
        return if user.window_at(at).is_none() { Ok(()) } else { Err(unsupported(api, User32Case::SetCursorPosSameSpot)) };
    }
    super::move_cursor(user, env, at.x, at.y)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: カーソルの位置を POINT に書いて TRUE。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn get_cursor_pos(ctx: &mut Ctx<'_, '_, User>, (point,): (u32,)) -> Result<Reply, End> {
    let cursor = ctx.dll().desktop.cursor;
    crate::win::user32::frame::write_point(ctx, point, [cursor.x, cursor.y])
}

/// GetCursorInfo の答える、画面のカーソルの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sight {
    /// 見えない。
    Hidden,
    /// このカーソルが見える。
    Showing(Hcursor),
}

impl Sight {
    /// CURSORINFO の flags と hCursor。
    ///
    /// # 契約
    /// - 後: 見えなければ (0, 0)、見えれば (CURSOR_SHOWING, ハンドル) @kani(user_cursor_sight)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self) -> (u32, u32))]
    const fn words(self) -> (u32, u32) {
        /// CURSOR_SHOWING。
        const SHOWING: u32 = 1;
        match self {
            Sight::Hidden => (0, 0),
            Sight::Showing(cursor) => (SHOWING, cursor.0),
        }
    }
}

/// 表示の数が `count`、今のカーソルが `cursor` のスレッドのウィンドウの上の、画面のカーソルの様子。
///
/// # 契約
/// - 拒む: 数が 0 以上で今のカーソルが無ければ (測っていない) `None`
/// - 後: 数が負なら見えず、0 以上なら今のカーソルが見える @kani(user_cursor_sight) @test(sake::guests cursorinfo_matches_japanese_windows)
///
/// 篩型で絞らない: 数とハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(i32, Option<Hcursor>) -> Option<Sight>)]
const fn sight(count: i32, cursor: Option<Hcursor>) -> Option<Sight> {
    match cursor {
        _ if count < 0 => Some(Sight::Hidden),
        Some(cursor) => Some(Sight::Showing(cursor)),
        None => None,
    }
}

/// CURSORINFO の大きさ。
const CURSORINFO_LEN: u32 = 20;

/// GetCursorInfo: 画面のカーソルの様子と位置。
///
/// Windows 実機 (マウスの無い 808、guest/cursorinfo.ja-golden): カーソルの下がこのアプリのウィンドウなら、そのスレッドの表示の数
/// (ShowCursor) が 0 以上のときだけ見える。下にこのアプリのウィンドウが無ければ、このアプリの表示の数に関わらず見えない。
/// 答えの構造体の cbSize は 0 に書き換わる。
///
/// # 契約
/// - 拒む: 見えるカーソルが無いスレッドのウィンドウの上か、kome の失敗なら `End`
/// - 後: 20 でない cbSize は何も書かずに ERROR_INVALID_PARAMETER で FALSE、触れられない構造体は [`WinError::of_buffer`] で FALSE。他は (0, flags, hCursor, x, y) を書いて TRUE で、最後のエラーは変えない @test(sake::guests cursorinfo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn get_cursor_info(ctx: &mut Ctx<'_, '_, User>, (info,): (u32,)) -> Result<Reply, End> {
    let process = ctx.core().process;
    let size = match abi::read_value::<u32>(process, ctx.env(), Va::new(info)).or_fault()? {
        Ok(size) => size,
        Err(fault) => return ctx.fail(WinError::of_buffer(fault), FALSE),
    };
    if size != CURSORINFO_LEN {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let user = ctx.dll();
    let at = user.desktop.cursor;
    let under = user.window_at(at).and_then(|hwnd| user.window(hwnd.0));
    let sight = match under {
        Some(window) => sight(user.cursors.count(window.thread), user.cursors.of(window.thread)).ok_or(unsupported("GetCursorInfo", User32Case::NoCursorOverWindow))?,
        None => Sight::Hidden,
    };
    let (flags, cursor) = sight.words();
    let words = [0, flags, cursor, at.x.cast_unsigned(), at.y.cast_unsigned()];
    match abi::write_bytes(process, ctx.env(), Va::new(info), &le_bytes(&words)).or_fault()? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(fault) => ctx.fail(WinError::of_buffer(fault), FALSE),
    }
}

/// カーソルの囲いを解く ClipCursor (NULL) の答え。
///
/// # 契約
/// - 拒む: 矩形があれば `None`
/// - 後: TRUE @kani(user_clip_release)
///
/// 篩型で絞らない: 番地はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn unclipped(rect: u32) -> Option<u32> {
    if rect == 0 { Some(TRUE) } else { None }
}

/// ClipCursor: カーソルの動ける範囲。範囲を狭める長方形は受けないので、いつも画面の全体。
///
/// # 契約
/// - 拒む: NULL でない長方形なら `Unsupported`
/// - 後: NULL は範囲を画面の全体にして TRUE。最後のエラーは変えない @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn clip_cursor(_: &mut Ctx<'_, '_, User>, (rect,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(unclipped(rect).ok_or(unsupported("ClipCursor", User32Case::ClipCursorRect))?))
}

#[cfg(kani)]
mod proofs;
