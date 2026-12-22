//! 文字の挿入点 (user32 の `CreateCaret`・`SetCaretPos`・`GetCaretPos`・`DestroyCaret`)。
//!
//! 挿入点はメッセージの列 (スレッド) に一つで、作り直すと前のものに替わる。位置はスレッドが覚え、壊しても作り直しても変わらない (Windows 実機
//! guest/caret.golden の destroy.hidden と create の後の位置)。見せる ShowCaret は無いので、画面には何も描かない。

#[cfg(kani)]
mod proofs;

use std::collections::BTreeMap;

use kome::ThreadId;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use super::{Hwnd, Point};

/// 挿入点の関数。
pub static APIS: [Api; 4] = [
    api!(User32, "CreateCaret", create_caret),
    api!(User32, "SetCaretPos", set_caret_pos),
    api!(User32, "GetCaretPos", get_caret_pos),
    api!(User32, "DestroyCaret", destroy_caret),
];

/// スレッドの挿入点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret {
    /// 持つウィンドウ (挿入点が無ければ `None`)。
    pub owner: Option<Hwnd>,
    /// 最後に置いた位置 (ウィンドウのクライアントの左上から)。挿入点が無くても残る。コントロール (Edit) が自分のキャレットを
    /// 置いてからゲストが置き直すまでは、ゲストに見える位置が決まっていないので `None`。
    pub at: Option<Point>,
}

impl Default for Caret {
    /// 一度も置いていない挿入点。
    ///
    /// # 契約
    /// - 後: 持つウィンドウは無く、位置は (0, 0) @test(sake::guests caret::the_default_host_matches_windows)
    fn default() -> Caret {
        Caret { owner: None, at: Some(Point { x: 0, y: 0 }) }
    }
}

impl Caret {
    /// コントロールが自分のキャレットを置くので、挿入点を渡す。
    ///
    /// # 契約
    /// - 後: 挿入点は無くなり、位置も決まらない @kani(user_caret_keeps_its_place) @test(sake::guests dlgstart::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self))]
    pub const fn yield_to_control(&mut self) {
        *self = Caret { owner: None, at: None };
    }

    /// 挿入点を `owner` のものに作り直す。
    ///
    /// # 契約
    /// - 後: 持つウィンドウは `owner` で、位置は変わらない @kani(user_caret_keeps_its_place)
    /// - 変える: self.owner
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    const fn create(&mut self, owner: Hwnd) {
        self.owner = Some(owner);
    }

    /// 挿入点を `at` へ動かす。
    ///
    /// # 契約
    /// - 後: 挿入点があれば動かして真。無ければ何も変えずに偽 @kani(user_caret_keeps_its_place)
    /// - 変える: self.at
    ///
    /// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Point) -> bool)]
    const fn place(&mut self, at: Point) -> bool {
        if self.owner.is_none() {
            return false;
        }
        self.at = Some(at);
        true
    }

    /// 挿入点を壊す。
    ///
    /// # 契約
    /// - 後: 挿入点があれば消して真、無ければ偽。位置は変わらない @kani(user_caret_keeps_its_place)
    /// - 変える: self.owner
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    const fn destroy(&mut self) -> bool {
        self.owner.take().is_some()
    }

    /// 壊れるウィンドウ `hwnd` の挿入点なら消す。
    ///
    /// # 契約
    /// - 後: `hwnd` の挿入点は無くなり、他のウィンドウの挿入点と位置は変わらない @kani(user_caret_keeps_its_place) @test(sake::guests caret::the_default_host_matches_windows)
    /// - 変える: self.owner
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub fn forget(&mut self, hwnd: Hwnd) {
        if self.owner == Some(hwnd) {
            self.owner = None;
        }
    }
}

/// 呼んだスレッドのキャレットをコントロールが持っていなければ、ゲストの挿入点。
///
/// # 契約
/// - 拒む: Edit か RICHEDIT が自分のキャレットを持っていれば `End`
/// - 後: 呼んだスレッドの挿入点の写し (無ければ一度も置いていないもの) @test(sake::guests caret::the_default_host_matches_windows)
fn own(ctx: &Ctx<'_, '_, User>, api: &'static str) -> Result<Caret, End> {
    let thread = ctx.thread();
    if ctx.dll().blinks.contains_key(&thread) {
        return Err(unsupported(api, User32Case::ControlCaret));
    }
    Ok(ctx.dll().carets.get(&thread).copied().unwrap_or_default())
}

/// スレッドごとの挿入点。
pub type Carets = BTreeMap<ThreadId, Caret>;

/// # 契約
/// - 拒む: NULL でない無いウィンドウか、別のスレッドのウィンドウか、コントロールがキャレットを持っていれば `End`
/// - 後: 呼んだスレッドの挿入点を、位置を変えずに `hwnd` のものに作り直して TRUE (大きさと形は見ず、最後のエラーは変えない)。NULL なら前の挿入点を残して ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests caret::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_caret(ctx: &mut Ctx<'_, '_, User>, (hwnd, _, _, _): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateCaret";
    if hwnd == 0 {
        return ctx.fail(WinError::INVALID_WINDOW_HANDLE, FALSE);
    }
    let thread = ctx.thread();
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != thread {
        return Err(unsupported(API, User32Case::OtherThreadsWindow));
    }
    let mut caret = own(ctx, API)?;
    caret.create(Hwnd(hwnd));
    ctx.dll_mut().carets.insert(thread, caret);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: コントロールがキャレットを持っているか、最後のエラーを書けなければ `End`
/// - 後: 呼んだスレッドの挿入点があれば動かして TRUE (最後のエラーは変えない)、無ければ ERROR_ACCESS_DENIED で FALSE @test(sake::guests caret::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn set_caret_pos(ctx: &mut Ctx<'_, '_, User>, (x, y): (u32, u32)) -> Result<Reply, End> {
    let at = Point { x: x.cast_signed(), y: y.cast_signed() };
    let thread = ctx.thread();
    let mut caret = own(ctx, "SetCaretPos")?;
    if !caret.place(at) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    ctx.dll_mut().carets.insert(thread, caret);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: コントロールがキャレットを持っているか、置いてからゲストが置き直していないか、kome の失敗なら `End`
/// - 後: 呼んだスレッドの最後に置いた位置 (挿入点が無くても。置いていなければ (0, 0)) を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests caret::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_caret_pos(ctx: &mut Ctx<'_, '_, User>, (out,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetCaretPos";
    let at = own(ctx, API)?.at.ok_or(unsupported(API, User32Case::ControlCaret))?;
    match ctx.write_or_raise(Va::new(out), &crate::guest::le_bytes(&[at.x.cast_unsigned(), at.y.cast_unsigned()]))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: コントロールがキャレットを持っているか、最後のエラーを書けなければ `End`
/// - 後: 呼んだスレッドの挿入点があれば位置を残して消して TRUE (最後のエラーは変えない)、無ければ ERROR_ACCESS_DENIED で FALSE @test(sake::guests caret::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
fn destroy_caret(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let mut caret = own(ctx, "DestroyCaret")?;
    if !caret.destroy() {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    ctx.dll_mut().carets.insert(thread, caret);
    Ok(Reply::Return(TRUE))
}
